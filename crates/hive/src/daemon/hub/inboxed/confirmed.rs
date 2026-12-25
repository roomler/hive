//! The confirmation of the standing rules in the hub (`inbox/confirmed.rs`): the person confirms what
//! they were shown, a rule answers from then on in the projects and folders that they saw, and what
//! lapsed is written, over a restart too. The folders of a [`Case`] lie on the disk.

use hive_api::contract::door::OpenRequest;
use hive_api::contract::inbox::{DeclaredRules, RuleLapse, RulesRefused, SpelledRules};
use hive_api::contract::views::One;
use hive_core::id::{AgentId, NodeId};
use hive_store::blobs::clean::passed;
use serde_json::json;

use super::folders::Case;
use super::served::{get, send, send_by};
use super::*;
use crate::daemon::inbox::confirmed::Declares;
use crate::sanitizer::HomeSanitizer;
use crate::sanitizer::tests::guarding;

/// Where the person confirms.
pub(super) const CONFIRM: &str = "/v1/inbox/rules/confirm";

/// A rule that takes the recommendation of a question after half an hour, and one that asks.
pub(super) const RULES: &str = r#"
[[rule]]
name = "half-an-hour"
recommended = { kinds = ["question"], after = "30m" }

[[rule]]
name = "never-quietly"
ask = { consequences = ["deletes"] }
"#;

/// The same without the one that answers.
pub(super) const ASKS: &str = r#"
[[rule]]
name = "never-quietly"
ask = { consequences = ["deletes"] }
"#;

/// What the inbox file `own` declares in a home with no project.
pub(super) fn files(own: &str) -> Arc<Declares> {
    Arc::new(Declares::of_files(Some(own), &[]))
}

/// The declared rules, as the API gives them.
pub(super) fn declared(hubbed: &mut Hubbed) -> DeclaredRules {
    let (status, body) = get(hubbed, "/v1/inbox/rules/declared");
    assert_eq!(status, 200, "{body}");
    let one: One<DeclaredRules> = serde_json::from_value(body).expect("the declared rules");
    one.item
}

/// A hub with the setting on whose files declare `RULES`.
fn declaring() -> (Hubbed, Arc<SimulatedClock>) {
    let (mut hubbed, clock) = hubbed(true, Some(Arc::new(Clean)));
    hubbed.hub.define_standing(files(RULES));
    (hubbed, clock)
}

/// The person confirms by the `n`th command of the case what they are shown now.
pub(super) fn confirms(hubbed: &mut Hubbed, n: u8) {
    let shown = declared(hubbed);
    let request = shown.confirmation().expect("they can be confirmed");
    let (status, body) = send(hubbed, n, CONFIRM, &json!(request));
    assert_eq!(status, 202, "{body}");
}

/// The names of the rules in force, as `inbox.rules` lists them.
pub(super) fn in_force(hubbed: &mut Hubbed) -> Vec<String> {
    let (status, body) = get(hubbed, "/v1/inbox/rules");
    assert_eq!(status, 200, "{body}");
    let rules = body["items"].as_array().expect("a page").iter();
    let names = rules.map(|rule| rule["rule"].as_str().expect("a name").to_owned());
    names.collect()
}

/// Has the writer do what the rules ask of it, as the tick does.
pub(super) fn settles(hubbed: &mut Hubbed) -> bool {
    let Some(waiting) = hubbed.hub.settle_rules() else {
        return false;
    };
    hubbed.hub.rules_settled(waiting.kept_now());
    true
}

/// A daemon that starts `later` over the log and the body of what the person confirmed on `hubbed`,
/// and whose files declare `declares`.
pub(super) fn restarted(
    hubbed: &Hubbed,
    later: Duration,
    body: Option<&str>,
    declares: Arc<Declares>,
) -> (Hubbed, Arc<SimulatedClock>) {
    restarted_behind(None, hubbed, later, body, declares)
}

/// The same with the sanitizer `guard` of the home before the log.
fn restarted_behind(
    guard: Option<HomeSanitizer>,
    hubbed: &Hubbed,
    later: Duration,
    body: Option<&str>,
    declares: Arc<Declares>,
) -> (Hubbed, Arc<SimulatedClock>) {
    use hive_store::contract::Writer as _;
    let at = Timestamp::from_unix_millis(i64::try_from(T0).expect("a time")).expect("a time");
    let clock = Arc::new(SimulatedClock::new(at));
    clock.advance(later);
    let (moved, texts) = (Arc::clone(&clock), hubbed.texts());
    // The node is the same one: a confirmation counts on its own node alone.
    let node = hubbed.hub.installation.node;
    let again = hub_with(11, move |mut parts, token| {
        parts.adapters = vec![Arc::new(Closer::new())];
        parts.clock = moved;
        parts.installation.node = node;
        parts.store.append(texts).expect("the store takes the log");
        if let Some(body) = body {
            let put = parts.store.put(passed(body.as_bytes()));
            put.expect("the store takes the body");
        }
        parts.door.steer = true;
        Hub::with(
            parts,
            Given {
                token: Some(token),
                sanitizer: Some(Arc::new(Clean)),
                standing: declares,
                guard,
                ..Given::default()
            },
        )
    });
    (again, clock)
}

#[test]
fn a_rule_that_answers_comes_into_force_with_the_person_s_confirmation_of_what_they_saw() {
    let mut case = Case::new("confirmed-first");
    let item = case.asks("shop/src");
    let Case { hubbed, clock, .. } = &mut case;
    assert_eq!(in_force(hubbed), ["never-quietly"]);
    clock.advance(ms(60 * 60_000));
    assert!(hubbed.hub.fall_due().is_none(), "nobody confirmed the rule");
    let shown = declared(hubbed);
    let whole = shown.spelled();
    assert_eq!((whole.projects.len(), whole.rules.len()), (1, 2));
    assert_eq!(shown.declared, Some(whole.reference()));
    confirms(hubbed, 1);

    let given = of_kind(hubbed, "needs_you.rules_confirmed");
    assert_eq!(given.len(), 1);
    assert_eq!(given[0]["data"], json!({"rules": whole.reference()}));
    assert_eq!(given[0]["actor"]["kind"], "person");
    for place in ["run", "agent", "session", "turn"] {
        assert!(given[0][place].is_null(), "{place}");
    }
    let body = whole.reference();
    let read = hubbed
        .hub
        .on_the_writer(move |writer| Ok(writer.get(&body).ok()));
    let read = read.ok().flatten().expect("the store holds the body");
    assert_eq!(String::from_utf8(read).ok(), Some(whole.text()));
    assert_eq!(in_force(hubbed), ["half-an-hour", "never-quietly"]);
    let after = declared(hubbed);
    let confirmed = after.confirmed.expect("a confirmation");
    assert_eq!(json!(confirmed.event), given[0]["id"]);
    assert_eq!(Some(confirmed.rules), after.declared);

    // The person sees the item for a quarter of an hour first, however long it waited.
    assert!(hubbed.hub.fall_due().is_none());
    clock.advance(ms(15 * 60_000));
    ticks(hubbed);
    assert!(matches!(stands(hubbed, item), State::Taken(_)));
}

/// The projections of the hub may be behind the log for a moment, and the rules that stand with them. The job of the
/// writer asks its own copy, so a rule takes nothing by an earlier confirmation once the log holds a later one or a
/// lapse. Where the person confirmed the same rules again, the next tick takes it.
#[test]
fn a_rule_takes_nothing_by_a_confirmation_that_is_not_the_last_one_of_the_log() {
    use hive_store::contract::Writer as _;
    for what in ["the same rules", "other rules", "a lapse"] {
        let mut case = Case::new("confirmed-later");
        let item = case.asks("shop/src");
        let Case { hubbed, clock, .. } = &mut case;
        confirms(hubbed, 1);
        clock.advance(ms(60 * 60_000));
        let mut later = of_kind(hubbed, "needs_you.rules_confirmed").remove(0);
        let first = later["id"].clone();
        later["id"] = json!(EventId::new(clock.now(), [7; RANDOM_BYTES]));
        later["at"] = json!(clock.now());
        match what {
            "other rules" => {
                let mut others = declared(hubbed).spelled();
                others.rules.clear();
                later["data"]["rules"] = json!(others.reference());
            }
            "a lapse" => {
                let because = json!({"kind": "taken_out"});
                later["kind"] = json!("needs_you.rules_lapsed");
                later["actor"] = Value::Null;
                later["data"] = json!({
                    "confirmation": first,
                    "project": null,
                    "rules": ["half-an-hour"],
                    "because": because,
                });
            }
            _ => {}
        }
        let text = later.to_string();
        let wrote = (hubbed.hub).on_the_writer(move |writer| writer.append(vec![text]).map(drop));
        wrote.expect("the store takes it");
        ticks(hubbed);
        assert!(
            matches!(stands(hubbed, item), State::Open),
            "{what}: rule_takes in crates/hive/src/daemon/inbox.rs"
        );
        let again = (hubbed.hub.fall_due()).map(|waiting| waiting.kept_now());
        assert_eq!(again.is_some(), what == "the same rules", "{what}");
        if let Some(kept) = again {
            hubbed.hub.fell_due(kept);
            assert!(matches!(stands(hubbed, item), State::Taken(_)), "{what}");
        }
    }
}

/// A job of the tick may wait in the line of the writer right behind a confirmation of the person, which takes a rule
/// back or confirms the same rules anew. The hub knows of neither as it hands the job over, with the rules from before
/// it. The job runs behind the confirmation, so it answers by nothing from before it.
#[test]
fn a_job_right_behind_a_confirmation_answers_nothing_by_the_rules_from_before_it() {
    use hive_store::contract::Writer as _;

    use crate::daemon::keep::{InMemory, Keeper as _, QUEUE_OF_JOBS};
    for before in ["nothing", "the rule taken back", "the same rules"] {
        let mut case = Case::new("confirmed-in-the-line");
        let item = case.asks("shop/src");
        let Case { hubbed, clock, .. } = &mut case;
        confirms(hubbed, 1);
        clock.advance(ms(60 * 60_000));
        let mut rules = declared(hubbed).spelled();
        if before == "the rule taken back" {
            rules
                .rules
                .retain(|rule| rule.rule.as_str() != "half-an-hour");
            assert_eq!(rules.rules.len(), 1, "the one that asks");
        }
        let mut later = of_kind(hubbed, "needs_you.rules_confirmed").remove(0);
        later["id"] = json!(EventId::new(clock.now(), [7; RANDOM_BYTES]));
        later["at"] = json!(clock.now());
        later["data"]["rules"] = json!(rules.reference());

        // The writer is held, so what is handed to it waits in its line.
        let keeper = |store| {
            let (keeper, running) = InMemory::start(store, QUEUE_OF_JOBS)?;
            Ok((keeper.clone(), (keeper, running)))
        };
        let (line, _running) = hubbed.hub.hand_over(keeper).expect("a keeper");
        let (go, held) = std::sync::mpsc::channel::<()>();
        let holds = line.try_run(move |_| Ok(held.recv().is_ok()), drop);
        holds.expect("the line takes it");
        if before != "nothing" {
            let confirmation = line.try_run(
                move |writer| {
                    let put = writer.put(passed(rules.text().as_bytes()));
                    put.expect("the store takes the body");
                    writer.append(vec![later.to_string()]).map(drop)
                },
                drop,
            );
            confirmation.expect("the line takes it");
        }
        let job = hubbed.hub.fall_due().expect("the hub holds the rule due");
        go.send(()).expect("the writer waits");
        hubbed.hub.fell_due(job.kept_now());

        let confirmed = of_kind(hubbed, "needs_you.rules_confirmed").len();
        assert_eq!(confirmed, 1 + usize::from(before != "nothing"), "{before}");
        let answered = of_kind(hubbed, "needs_you.answered").len();
        assert_eq!(
            answered,
            usize::from(before == "nothing"),
            "{before}: rule_takes in crates/hive/src/daemon/inbox.rs"
        );
        // The hub took the confirmation with the job, and the next tick answers by what it confirms.
        while let Some(comparing) = hubbed.hub.rules_to_compare() {
            drop(hubbed.hub.rules_compared(comparing.run()));
        }
        clock.advance(ms(45 * 60_000));
        let again = hubbed.hub.fall_due().map(|job| job.kept_now());
        assert_eq!(again.is_some(), before == "the same rules", "{before}");
        if let Some(kept) = again {
            hubbed.hub.fell_due(kept);
        }
        let is_taken = matches!(stands(hubbed, item), State::Taken(_));
        assert_eq!(is_taken, before != "the rule taken back", "{before}");
    }
}

#[test]
fn a_confirmation_of_other_rules_than_those_declared_is_a_conflict_and_writes_nothing() {
    let (mut hubbed, _) = declaring();
    let shown = declared(&mut hubbed).declared.expect("a hash");
    let more = format!("{RULES}[[rule]]\nname = \"all\"\nyes = {{ classes = [\"read\"] }}\n");
    hubbed.hub.define_standing(files(&more));
    let (status, body) = send(&mut hubbed, 1, CONFIRM, &json!({ "rules": shown }));
    assert_eq!((status, &body["error"]), (409, &json!("command_conflict")));
    assert!(of_kind(&hubbed, "needs_you.rules_confirmed").is_empty());
    assert_eq!(in_force(&mut hubbed), ["never-quietly"]);
    // The same command again is answered alike, also once the files say again what it names.
    hubbed.hub.define_standing(files(RULES));
    let again = send(&mut hubbed, 1, CONFIRM, &json!({ "rules": shown }));
    assert_eq!(again, (status, body));
    let (status, first) = send(&mut hubbed, 2, CONFIRM, &json!({ "rules": shown }));
    assert_eq!(status, 202, "{first}");
    hubbed.hub.define_standing(files(ASKS));
    let again = send(&mut hubbed, 2, CONFIRM, &json!({ "rules": shown }));
    assert_eq!(again, (202, first));
    assert_eq!(of_kind(&hubbed, "needs_you.rules_confirmed").len(), 1);
    // It names no confirmation before it, and there is one now.
    hubbed.hub.define_standing(files(RULES));
    let (status, body) = send(&mut hubbed, 4, CONFIRM, &json!({ "rules": shown }));
    assert_eq!((status, &body["error"]), (409, &json!("command_conflict")));
    assert_eq!(of_kind(&hubbed, "needs_you.rules_confirmed").len(), 1);
    for bad in [
        json!({}),
        json!({"rules": "x"}),
        json!({"rules": shown, "all": true}),
    ] {
        assert_eq!(send(&mut hubbed, 3, CONFIRM, &bad).0, 400, "{bad}");
    }
}

/// Two surfaces send a confirmation at once, each of what it showed. The writer takes the first, and
/// the hub does not know of it as it hands the second over.
#[test]
fn of_two_confirmations_at_once_the_second_is_judged_against_the_first() {
    use hive_store::contract::Writer as _;
    let (mut hubbed, clock) = declaring();
    confirms(&mut hubbed, 1);
    let shown = declared(&mut hubbed);
    let mut first = of_kind(&hubbed, "needs_you.rules_confirmed").remove(0);
    let at = clock.now().checked_add(ms(1)).expect("a time");
    first["id"] = json!(EventId::new(at, [6; RANDOM_BYTES]));
    first["at"] = json!(at);
    let first = first.to_string();
    hubbed
        .hub
        .on_the_writer(move |writer| writer.append(vec![first]).map(|_| ()))
        .expect("the writer takes the first");
    assert_eq!(declared(&mut hubbed), shown, "the hub does not know of it");
    let second = json!(shown.confirmation().expect("a confirmation"));
    let (status, body) = send(&mut hubbed, 2, CONFIRM, &second);
    assert_eq!((status, &body["error"]), (409, &json!("command_conflict")));
    assert_eq!(of_kind(&hubbed, "needs_you.rules_confirmed").len(), 2);
}

#[test]
fn only_the_person_confirms_the_rules() {
    let (mut hubbed, clock) = declaring();
    let agent = Actor::Agent {
        agent: AgentId::new(clock.now(), [4; RANDOM_BYTES]),
    };
    let door = &mut hubbed.hub.door;
    let code = door.codes.make(agent, [5; 32], clock.now()).code;
    let page = door
        .open(&OpenRequest { code }, [6; 32], clock.now())
        .expect("the code opens a page");
    let bearer = format!("Bearer {}", page.token.as_str());
    let rules = declared(&mut hubbed).declared.expect("a hash");
    let (status, body) = send_by(&mut hubbed, &bearer, 1, CONFIRM, &json!({ "rules": rules }));
    assert_eq!((status, &body["error"]), (422, &json!("command_refused")));
    assert!(of_kind(&hubbed, "needs_you.rules_confirmed").is_empty());
}

/// The sanitizer of phase 1 passes no words, so nobody can be shown the rules whole.
#[test]
fn rules_that_the_sanitizer_does_not_pass_cannot_be_confirmed() {
    let (mut hubbed, _) = hubbed(true, None);
    hubbed.hub.define_standing(files(RULES));
    let shown = declared(&mut hubbed);
    assert_eq!(shown.refused, Some(RulesRefused::NotPassed {}));
    let (whole, _) = declaring();
    let rules = SpelledRules::read(whole.hub.confirming.now().canonical()).expect("the rules");
    let body = json!({ "rules": rules.reference() });
    let (status, body) = send(&mut hubbed, 1, CONFIRM, &body);
    assert_eq!((status, &body["error"]), (422, &json!("command_refused")));
    assert!(of_kind(&hubbed, "needs_you.rules_confirmed").is_empty());
}

#[test]
fn a_rule_that_was_taken_out_waits_and_the_log_says_so_once() {
    let mut case = Case::new("confirmed-back");
    confirms(&mut case.hubbed, 1);
    let item = case.asks("shop/src");
    let (without, whole) = (case.files(ASKS), case.files(RULES));
    let Case { hubbed, clock, .. } = &mut case;
    assert!(!settles(hubbed), "nothing lapsed");
    // It is taken out and written back before the writer took anything of it.
    hubbed.hub.define_standing(without);
    hubbed.hub.define_standing(whole);
    clock.advance(ms(45 * 60_000));
    assert!(hubbed.hub.fall_due().is_none(), "it answers nothing");
    // Two ticks may ask for the same before the first is kept.
    let first = hubbed.hub.settle_rules().expect("a lapse");
    let second = hubbed.hub.settle_rules().expect("the same lapse");
    hubbed.hub.rules_settled(first.kept_now());
    hubbed.hub.rules_settled(second.kept_now());
    assert!(!settles(hubbed), "it is written");
    let lapsed = of_kind(hubbed, "needs_you.rules_lapsed");
    let given = of_kind(hubbed, "needs_you.rules_confirmed");
    assert_eq!(lapsed.len(), 1, "{lapsed:?}");
    assert_eq!(
        lapsed[0]["data"],
        json!({
            "confirmation": given[0]["id"],
            "project": null,
            "rules": ["half-an-hour"],
            "because": {"kind": "taken_out"},
        })
    );
    assert!(lapsed[0]["actor"].is_null() && lapsed[0]["run"].is_null());
    assert!(hubbed.hub.fall_due().is_none());
    assert_eq!(in_force(hubbed), ["never-quietly"]);
    let shown = declared(hubbed);
    assert_eq!(shown.rules[0].lapsed, Some(RuleLapse::TakenOut));
    // A second confirmation in the same millisecond is the later one.
    confirms(hubbed, 2);
    assert_eq!(in_force(hubbed), ["half-an-hour", "never-quietly"]);
    clock.advance(ms(30 * 60_000));
    ticks(hubbed);
    assert!(matches!(stands(hubbed, item), State::Taken(_)));
}

/// The daemon gives its hub the sanitizer of the home and no other. What the person is shown passes that one, so they
/// can confirm it, and not the one that passes nothing.
#[test]
fn a_hub_with_the_sanitizer_of_the_home_alone_takes_a_confirmation() {
    let (sanitizer, _, _) = guarding();
    sanitizer.ready();
    let mut hubbed = hub_with(7, move |mut parts, token| {
        parts.adapters = vec![Arc::new(Closer::new())];
        parts.door.steer = true;
        Hub::with(
            parts,
            Given {
                token: Some(token),
                guard: Some(sanitizer),
                ..Given::default()
            },
        )
    });
    hubbed.hub.define_standing(files(RULES));
    confirms(&mut hubbed, 1);
    assert_eq!(in_force(&mut hubbed), ["half-an-hour", "never-quietly"]);
}

/// The job that writes what lapsed appends by itself, and through the door of the home as every other: where the
/// sanitizer is closed, the log says that something passed unchecked.
#[test]
fn what_lapsed_passes_the_door_of_the_home() {
    let (mut before, _) = declaring();
    confirms(&mut before, 1);
    let body = before.hub.confirming.now().canonical().to_owned();
    for closed in [false, true] {
        let (sanitizer, told, _) = guarding();
        if closed {
            told.closes(Some("the key is out of reach"));
        }
        sanitizer.ready();
        let (guard, later) = (Some(sanitizer), ms(1_000));
        let (after, _) = restarted_behind(guard, &before, later, Some(&body), files(ASKS));
        assert_eq!(of_kind(&after, "needs_you.rules_lapsed").len(), 1);
        let unchecked = of_kind(&after, "secret.passed").len();
        assert_eq!(unchecked, usize::from(closed));
    }
}

/// The last confirmation by its time counts, so one that the person gives after the clock was set
/// back is written after the one before it.
#[test]
fn a_confirmation_is_later_than_the_one_before_it_whatever_the_clock_says() {
    let (mut hubbed, clock) = declaring();
    confirms(&mut hubbed, 1);
    let mut first = of_kind(&hubbed, "needs_you.rules_confirmed").remove(0);
    let ahead = clock.now().checked_add(ms(86_400_000)).expect("a time");
    first["id"] = json!(EventId::new(ahead, [6; RANDOM_BYTES]));
    first["at"] = json!(ahead);
    let texts = vec![first.to_string()];
    hubbed.hub.grow(texts).expect("the log grows");
    hubbed.hub.define_standing(files(ASKS));
    confirms(&mut hubbed, 2);
    let confirmed = declared(&mut hubbed).confirmed.expect("a confirmation");
    assert!(confirmed.at > ahead);
    assert_eq!(Some(confirmed.rules), declared(&mut hubbed).declared);
    assert!(
        !settles(&mut hubbed),
        "the rule that went is not of this one"
    );
    // Where the clock is later than the one before, a confirmation is of the time at which it was given.
    clock.advance(ms(2 * 86_400_000));
    confirms(&mut hubbed, 3);
    let confirmed = declared(&mut hubbed).confirmed.expect("a confirmation");
    assert_eq!(confirmed.at, clock.now());
}

/// A later build may have written an event of the two kinds that this one cannot read. It may have
/// taken rules out of force, so none answers until the person confirms them to this build. An event
/// of another node says nothing of this one.
#[test]
fn an_event_of_a_later_build_keeps_every_rule_out_until_a_confirmation_after_it() {
    for kind in ["needs_you.rules_confirmed", "needs_you.rules_lapsed"] {
        let (mut hubbed, clock) = declaring();
        confirms(&mut hubbed, 1);
        let first = of_kind(&hubbed, "needs_you.rules_confirmed").remove(0);
        // It is of a time that the clock of this daemon has not reached.
        let ahead = clock.now().checked_add(ms(86_400_000)).expect("a time");
        let later = |node: NodeId, n: u8| {
            let mut event = first.clone();
            event["id"] = json!(EventId::new(ahead, [n; RANDOM_BYTES]));
            event["at"] = json!(ahead);
            event["node"] = json!(node);
            event["kind"] = json!(kind);
            event["version"] = json!(2);
            event.to_string()
        };
        let other = NodeId::new(clock.now(), [9; RANDOM_BYTES]);
        hubbed.hub.grow(vec![later(other, 7)]).expect("it grows");
        assert_eq!(in_force(&mut hubbed), ["half-an-hour", "never-quietly"]);
        let own = hubbed.hub.installation.node;
        hubbed.hub.grow(vec![later(own, 8)]).expect("it grows");
        assert_eq!(
            in_force(&mut hubbed),
            ["never-quietly"],
            "a rule answers after an event {kind} that this build cannot read"
        );
        assert_eq!(declared(&mut hubbed).confirmed, None, "{kind}");
        assert!(!settles(&mut hubbed), "nothing is known to have lapsed");
        confirms(&mut hubbed, 2);
        assert_eq!(in_force(&mut hubbed), ["half-an-hour", "never-quietly"]);
    }
}

/// Such an event may not say in words of this build when it happened. No confirmation of this build comes
/// after it then, and the person is told so and not that the rules are confirmed.
#[test]
fn a_confirmation_that_would_not_count_is_refused_with_what_helps() {
    let (mut hubbed, clock) = declaring();
    confirms(&mut hubbed, 1);
    let mut later = of_kind(&hubbed, "needs_you.rules_confirmed").remove(0);
    later["id"] = json!(EventId::new(clock.now(), [8; RANDOM_BYTES]));
    later["at"] = json!("at some time");
    later["version"] = json!(2);
    let grown = hubbed.hub.grow(vec![later.to_string()]);
    grown.expect("the log grows");
    assert_eq!(in_force(&mut hubbed), ["never-quietly"]);
    let shown = declared(&mut hubbed);
    assert_eq!(shown.confirmed, None);
    let request = shown.confirmation().expect("they can be shown whole");
    let events = hubbed.texts();
    let (status, body) = send(&mut hubbed, 2, CONFIRM, &json!(request));
    assert_eq!((status, &body["error"]), (422, &json!("command_refused")));
    let says = body["message"].as_str().expect("a message");
    assert!(says.contains("update Hive"), "{says}");
    assert_eq!(hubbed.texts(), events, "nothing was written");
    assert_eq!(in_force(&mut hubbed), ["never-quietly"]);
}

#[test]
fn a_restart_keeps_what_the_person_confirmed_and_judges_the_words_before_it_serves() {
    let mut case = Case::new("confirmed-over");
    confirms(&mut case.hubbed, 1);
    let waited = case.asks("shop/src");
    let mut same = case.restarted(RULES);
    assert_eq!(
        in_force(&mut same.hubbed),
        ["half-an-hour", "never-quietly"]
    );
    assert!(of_kind(&same.hubbed, "needs_you.rules_lapsed").is_empty());
    let item = same.asks("shop/src");
    assert!(same.is_taken(item));
    // The folder in which an item was asked is in no event, so it is not known after the start.
    assert_eq!(stands(&same.hubbed, waited), State::Open);

    let (mut before, _) = declaring();
    confirms(&mut before, 1);
    let body = before.hub.confirming.now().canonical().to_owned();
    let later = ms(1_000);

    // A session wrote other words while the daemon was off.
    let other = RULES.replace("30m", "1s");
    let (mut changed, _) = restarted(&before, later, Some(&body), files(&other));
    let lapsed = of_kind(&changed, "needs_you.rules_lapsed");
    assert_eq!(lapsed.len(), 1, "written as the hub was made");
    assert_eq!(lapsed[0]["data"]["because"], json!({"kind": "changed"}));
    assert_eq!(in_force(&mut changed), ["never-quietly"]);
    // And it does not come back with the old words, over another restart either.
    changed.hub.define_standing(files(RULES));
    assert_eq!(in_force(&mut changed), ["never-quietly"]);
    let (mut again, _) = restarted(&changed, ms(2_000), Some(&body), files(RULES));
    assert_eq!(in_force(&mut again), ["never-quietly"]);
    assert_eq!(of_kind(&again, "needs_you.rules_lapsed").len(), 1);

    // A store that lost the body knows no more what the person confirmed, but where the files say those
    // same words to this moment, as the reference of the confirmation tells.
    let (mut lost, _) = restarted(&before, later, None, files(&other));
    assert_eq!(in_force(&mut lost), ["never-quietly"]);
    assert_eq!(declared(&mut lost).confirmed, None);
    assert!(of_kind(&lost, "needs_you.rules_lapsed").is_empty());
    let (mut same, _) = restarted(&before, later, None, files(RULES));
    assert_eq!(in_force(&mut same), ["half-an-hour", "never-quietly"]);
}

/// The registry reads a checkout once a session starts in it, so after a start the confirmed folders
/// are read first: until then nothing lapses for them and no rule answers in them.
#[test]
fn over_a_restart_a_rule_answers_in_a_project_once_its_folder_is_read_where_it_was() {
    let mut case = Case::new("confirmed-seen");
    confirms(&mut case.hubbed, 1);
    let mut again = case.restarted_without(RULES, &["shop"]);
    let shop = case.work.path("shop");
    assert_eq!(again.hubbed.hub.folders_to_load(), Some(vec![shop.clone()]));
    let item = again.asks("shop");
    assert!(!again.is_taken(item), "its folder is not read");
    assert!(!settles(&mut again.hubbed), "and nothing lapsed");
    let whole = again.files(RULES);
    again.hubbed.hub.define_standing(whole.clone());
    assert_eq!(again.hubbed.hub.folders_to_load(), Some(Vec::new()));
    assert!(!settles(&mut again.hubbed));
    assert!(again.is_taken(item));

    // Its file gives it another name while the daemon is off, so it stands at another place.
    case.work
        .project("shop", case.project, "name = \"other\"\n");
    let mut moved = case.restarted(RULES);
    let lapsed = of_kind(&moved.hubbed, "needs_you.rules_lapsed");
    assert_eq!(lapsed.len(), 1, "{lapsed:?}");
    assert_eq!(lapsed[0]["data"]["because"]["kind"], "project_left");
    assert_eq!(lapsed[0]["data"]["rules"], json!(["half-an-hour"]));
    assert_eq!(in_force(&mut moved.hubbed), ["never-quietly"]);
    let item = moved.asks("shop");
    assert!(!moved.is_taken(item), "the project is another one");
}

/// The rules are held against the files while the setting is off, so that nothing that happened then
/// is missed once it is on.
#[test]
fn a_rule_that_is_taken_out_while_the_setting_is_off_lapses_as_well() {
    let (mut hubbed, _) = declaring();
    confirms(&mut hubbed, 1);
    hubbed.hub.door.steer = false;
    hubbed.hub.define_standing(files(ASKS));
    assert!(settles(&mut hubbed));
    hubbed.hub.define_standing(files(RULES));
    hubbed.hub.door.steer = true;
    assert_eq!(in_force(&mut hubbed), ["never-quietly"]);
}
