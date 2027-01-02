use std::sync::Arc;

use hive_adapter::Observed;
use hive_api::contract::cost::CostLine;
use hive_api::contract::findings::FindingView;
use hive_api::contract::query::Day;
use hive_api::contract::router::RouterSessionView;
use hive_api::contract::tasks::TaskView;
use hive_api::contract::views::{
    AccountView, AgentView, NodeView, PlacementView, ProjectView, RunTree, RunView, Uses,
};
use hive_api::server::read::Whole;
use hive_core::clock::Draw;
use hive_core::id::{AgentId, ProjectId, RANDOM_BYTES, RunId};
use hive_core::spine::{EndCause, Project};
use hive_core::time::{Duration, Timestamp};
use hive_orch::rotation::policy::Doing;
use hive_store::contract::{MemoryStore, Position, Store as _, StoreId, Writer as _};
use hive_store::log::follow::Followers;
use hive_store::projections::cost::Cost;
use hive_store::projections::cost::day::Zone;
use hive_store::projections::limits::Limits;
use hive_store::projections::tree::Tree;
use hive_store::projections::tree::activity::{Activity, Online};
use hive_testkit::golden::samples::Sample;
use hive_testkit::runner::bench;
use serde_json::{Value, json};

use super::super::plan::by_policy;
use super::*;
use crate::cli::look::fake;
use crate::daemon::hub::NotWritten;
use crate::daemon::served::{Flight, Handing, PartJob, Sees};

/// The views of a daemon that shows one session with its run, its agent, its account and its node. Another account, of which
/// nothing is left, stands in front of that of the session.
#[derive(Clone)]
pub struct One {
    pub session: Value,
    pub agent: Value,
    pub account: Value,
    /// The session with which the agent went on, or `null`.
    pub later: Value,
}

fn read<T: serde::de::DeserializeOwned>(view: &Value) -> T {
    serde_json::from_value(view.clone()).expect("a view reads")
}

impl One {
    /// An idle session of the agent `picker-1` of the run `apples`, on the account `personal`, of which 40 %
    /// is used. Its context takes 61 % of its window, and its cache is warm.
    pub fn new() -> Self {
        let mut session = fake::session(9, (12, 13), "idle", Some(4), Some(61));
        session["idle_for"] = json!("person");
        session["session"]["harness_id"] = json!("33333333-3333-4333-8333-333333333333");
        session["session"]["placement"]["account"] =
            fake::account(30, Some("personal"), Some(1), json!([]))["reference"].clone();
        let mut agent = fake::agent_view(13, 12, "picker-1");
        agent["agent"]["role"] = json!({"kind": "role", "role": "picker"});
        agent["current"] = session["session"]["id"].clone();
        let limits = json!([fake::limit(30, "five_hour", 40, Some(60), None, None)]);
        Self {
            session,
            agent,
            account: fake::account(30, Some("personal"), Some(1), limits),
            later: Value::Null,
        }
    }

    /// The session is one of `agent`.
    pub fn is_of(&mut self, agent: AgentId) {
        self.session["session"]["agent"] = json!(agent);
        self.agent["agent"]["id"] = json!(agent);
    }

    /// The agent has gone on in another session since, which lives or has `ended`. Gives its id.
    pub fn goes_on(&mut self, ended: bool) -> SessionId {
        let mut later = self.session.clone();
        later["session"]["id"] = json!(fake::id::<SessionId>(90));
        if ended {
            later["state"] = json!("ended");
            later["idle_for"] = Value::Null;
            later["session"]["end"] = json!({"at": fake::after(3), "cause": {"kind": "closed"}});
        }
        self.agent["current"] = later["session"]["id"].clone();
        self.later = later;
        read(&self.agent["current"])
    }

    pub fn view(&self) -> SessionView {
        read(&self.session)
    }
}

impl Whole for One {
    fn projects(&self) -> &[Project] {
        &[]
    }

    fn projects_at(&self, _: &Position) -> &[Project] {
        &[]
    }

    fn project_of(&self, _: RunId) -> Option<ProjectId> {
        None
    }

    fn project_views(&self) -> Vec<ProjectView> {
        Vec::new()
    }

    fn runs(&self) -> Vec<RunView> {
        let run = fake::run_view(12, "apples", "orchard", 5, (0, 0), 1, 0, None);
        vec![read(&run)]
    }

    fn run_tree(&self, _: RunId) -> Option<RunTree> {
        None
    }

    fn agents(&self) -> Vec<AgentView> {
        vec![read(&self.agent)]
    }

    fn uses(&self, _: AgentId) -> Option<Uses> {
        None
    }

    fn sessions(&self) -> Vec<SessionView> {
        let later = (!self.later.is_null()).then(|| read(&self.later));
        [self.view()].into_iter().chain(later).collect()
    }

    fn placements(&self) -> Vec<PlacementView> {
        Vec::new()
    }

    fn tasks(&self) -> Vec<TaskView> {
        Vec::new()
    }

    fn accounts(&self) -> Vec<AccountView> {
        let used_up = json!([fake::limit(31, "five_hour", 100, Some(60), None, None)]);
        let other = fake::account(31, Some("work"), Some(2), used_up);
        vec![read(&other), read(&self.account)]
    }

    fn nodes(&self) -> Vec<NodeView> {
        vec![read(&fake::node(902, Some("shed")))]
    }

    fn cost_lines(&self) -> Vec<CostLine> {
        Vec::new()
    }

    fn today(&self) -> Day {
        Day::try_from("2030-01-07".to_owned()).expect("a day")
    }

    fn router_sessions(&self) -> Result<Vec<RouterSessionView>, Problem> {
        Ok(Vec::new())
    }

    fn findings(&self) -> Result<Vec<FindingView>, Problem> {
        Ok(Vec::new())
    }
}

/// The projections of a daemon that follows the session of a view: that of the sample `cache`, under the
/// ids of the view.
pub struct Log(Followers);

impl Log {
    /// The log of the session of `one` up to `until`.
    fn of(one: &One, until: &str) -> Self {
        Self::told(one, until, ("", ""))
    }

    /// The log of the session of `one` up to `until`, with the words `said` in place of others in its events.
    fn told(one: &One, until: &str, said: (&str, &str)) -> Self {
        let until: Timestamp = until.parse().expect("a time");
        let ids = [
            (
                "01b9061d-e500-7465-943b-49216a17f060",
                &one.session["session"]["id"],
            ),
            (
                "01b9061d-e500-7fce-a31d-84578afb73e4",
                &one.session["session"]["agent"],
            ),
            ("01b9061d-e500-7c4d-a41f-1bcc1b2182d7", &one.session["run"]),
        ];
        let texts = Sample::Cache.read().expect("the sample reads").texts;
        let texts = texts.into_iter().filter(|text| {
            let event: Value = serde_json::from_str(text).expect("an event is JSON");
            read::<Timestamp>(&event["at"]) <= until
        });
        let texts = texts.map(|text| {
            ids.iter().fold(text, |text, (of, id)| {
                text.replace(of, id.as_str().expect("an id"))
            })
        });
        let texts = texts.map(|text| match said {
            ("", _) => text,
            (of, by) => text.replace(of, by),
        });
        let draw = Draw::given(until, [5; RANDOM_BYTES]);
        let mut store = MemoryStore::new(StoreId::new(draw));
        store.append(texts.collect()).expect("the store takes them");
        let mut seen = Followers::new();
        seen.add(Tree::default()).expect("one tree");
        seen.add(Activity::default()).expect("one activity");
        seen.add(Inbox::new()).expect("one inbox");
        seen.add(Limits::default()).expect("one of the limits");
        seen.add(Cost::new(bench::prices(Timestamp::MIN), Zone::utc()))
            .expect("one cost");
        seen.rebuild(&store.reader()).expect("the log reads");
        Self(seen)
    }

    /// The log where the last turn of the session ended.
    pub fn at_rest(one: &One) -> Self {
        Self::of(one, "2030-01-09T10:02:30.000Z")
    }

    /// The log where the last turn of the session ended, whose last request went to a dearer model.
    pub fn of_two_models(one: &One) -> Self {
        let last = r#""harness_id":"r3","model":"#;
        let of = format!("{last}\"fake-model\"");
        let by = format!("{last}\"{}\"", bench::MODELS[1].name);
        Self::told(one, "2030-01-09T10:02:30.000Z", (&of, &by))
    }

    /// The log before the session began, as the daemon holds one that ended long ago.
    pub fn before_it(one: &One) -> Self {
        Self::of(one, "2030-01-09T09:00:00.000Z")
    }

    pub fn inbox(&self) -> &Inbox {
        self.0.get().expect("the inbox")
    }

    pub fn facts(&self) -> StoreFacts<'_> {
        StoreFacts {
            tree: self.0.get().expect("the tree"),
            activity: self.0.get().expect("the activity"),
            cost: self.0.get().expect("the cost"),
            limits: self.0.get().expect("the limits"),
            accounts: &[],
            online: Online {
                after_report: Duration::ZERO,
                here: None,
            },
        }
    }
}

/// What the daemon shows of the session of `one` at the end of its turn, to policy that takes 1,000 tokens for
/// a large context.
fn shown(one: &One) -> Option<Shown> {
    shown_by(one, &Log::at_rest(one))
}

/// A rotation by policy of the session of [`One::new`].
pub fn one_plan() -> Plan {
    shown(&One::new()).expect("it shows").plan
}

fn shown_by(one: &One, log: &Log) -> Option<Shown> {
    of(
        one,
        (&log.facts(), log.inbox()),
        &one.view(),
        (by_policy(), Some(" Go on.\n".to_owned())),
        1_000,
    )
    .expect("the views read")
}

/// The document of a rotation names what the person sees of the agent, and the decision takes the numbers
/// that the daemon shows.
#[test]
fn a_session_is_copied_as_the_daemon_shows_it() {
    let one = One::new();
    let shown = shown(&one).expect("the session shows");
    let plan = &shown.plan;
    let view = one.view();
    assert_eq!(
        (plan.run_name.as_str(), plan.agent_name.as_str()),
        ("apples", "picker-1")
    );
    assert_eq!(
        plan.role.as_ref().map(ToString::to_string).as_deref(),
        Some("picker")
    );
    assert_eq!(plan.account.as_deref(), Some("personal"));
    assert_eq!(plan.node_name.as_deref(), Some("shed"));
    assert_eq!(
        (plan.session, plan.agent),
        (view.session.id, view.session.agent)
    );
    assert_eq!((plan.run, plan.project), (view.run, view.project));
    assert_eq!(plan.ran, view.session.placement);
    assert_eq!((plan.end, plan.tier), (None, None));
    assert_eq!(plan.words.as_deref(), Some("Go on."));
    assert_eq!(plan.actor, by_policy());
    assert_eq!(shown.inside, Inside::NOTHING);
    assert!(shown.turn_left && shown.warm);
    assert_eq!((shown.context, shown.large), (Some(2_000), 1_000));
    assert_eq!(shown.share.map(Share::parts), Some(610_000));
    assert_eq!(shown.cold_at, view.cache.map(|cache| cache.cold_at));
}

/// A writer whose look at what the daemon shows runs again, as where the store moved on beside it.
struct LooksAgain(One);

impl Write for LooksAgain {
    fn write(&self, _: PartJob) -> Result<(), NotWritten> {
        Err(NotWritten::Lost)
    }

    fn hand(&self, _: Handing) -> Result<Observed, NotWritten> {
        Err(NotWritten::Lost)
    }

    fn ask_shadow(&self) {}

    fn flight(&self) -> Arc<Flight> {
        Arc::default()
    }

    fn shows(&self, look: &mut Sees<'_>) {
        let log = Log::at_rest(&self.0);
        for _ in 0..2 {
            look(&self.0, &log.facts(), log.inbox());
        }
    }
}

/// A session is shown once, also where the look runs again.
#[test]
fn a_look_that_runs_again_shows_each_session_once() {
    let one = One::new();
    let session = one.view().session.id;
    let all = each(&LooksAgain(one), &[session], &by_policy(), 1_000);
    let sessions: Vec<SessionId> = all.iter().map(|shown| shown.plan.session).collect();
    assert_eq!(sessions, [session]);
}

/// The session with which the agent goes on is named while it lives.
#[test]
fn the_session_in_which_the_agent_goes_on_is_named_while_it_lives() {
    let first = shown(&One::new()).expect("it shows");
    assert_eq!((first.latest, first.goes_on_in), (true, None));
    for ended in [false, true] {
        let mut one = One::new();
        let later = one.goes_on(ended);
        let shown = shown(&one).expect("it shows");
        let goes_on_in = (!ended).then_some(later);
        assert_eq!((shown.latest, shown.goes_on_in), (false, goes_on_in));
    }
}

/// What runs in a session is read from the tree. One that lives and that the tree does not hold is not
/// copied, since nobody can say what would end with it. One that ended long ago shows as any other.
#[test]
fn what_a_session_does_and_what_its_account_has_left_are_read_as_well() {
    let one = One::new();
    let works = Log::of(&one, "2030-01-09T10:00:20.000Z");
    let works = shown_by(&one, &works).expect("it shows");
    assert_eq!(works.inside.doing, Doing::Working);
    let folded = Log::before_it(&one);
    assert!(shown_by(&one, &folded).is_none());
    let mut ended = One::new();
    ended.session["state"] = json!("ended");
    ended.session["idle_for"] = Value::Null;
    ended.session["session"]["end"] = json!({"at": fake::after(3), "cause": {"kind": "closed"}});
    let ended = shown_by(&ended, &folded).expect("it shows");
    assert_eq!(ended.inside, Inside::NOTHING);
    assert_eq!(ended.plan.end, Some(EndCause::Closed {}));

    let mut used_up = One::new();
    let limits = json!([
        fake::limit(30, "five_hour", 40, Some(60), None, None),
        fake::limit(30, "weekly", 100, Some(600), None, None),
    ]);
    used_up.account = fake::account(30, Some("personal"), Some(1), limits);
    assert!(!shown(&used_up).expect("it shows").turn_left);
}

/// The context of a session is known where a request named it, and before its first prompt, when it has none.
/// One that the harness gave no id cannot be carried on, and words of white space are none.
#[test]
fn what_is_not_known_of_a_session_is_not_made_up() {
    let mut fresh = One::new();
    fresh.session["cache"] = Value::Null;
    fresh.session["context"] = Value::Null;
    fresh.session["session"]["placement"]["account"] = Value::Null;
    let unknown = shown(&fresh).expect("it shows");
    assert_eq!(
        (unknown.context, unknown.warm, unknown.share),
        (None, false, None)
    );
    assert_eq!((unknown.plan.account, unknown.turn_left), (None, true));
    fresh.session["state"] = json!("starting");
    fresh.session["idle_for"] = Value::Null;
    assert_eq!(shown(&fresh).expect("it shows").context, Some(0));
    let log = Log::at_rest(&fresh);
    let silent = of(
        &fresh,
        (&log.facts(), log.inbox()),
        &fresh.view(),
        (by_policy(), Some(" \n".to_owned())),
        1_000,
    );
    let silent = silent.expect("the views read").expect("it shows");
    assert_eq!(silent.plan.words, None);

    let mut nameless = One::new();
    nameless.session["session"]["harness_id"] = Value::Null;
    assert!(shown(&nameless).is_none());
}
