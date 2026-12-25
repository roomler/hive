//! Drawn orders of hooks over the line, each beside a hub that never folds and so has no line: every hook is
//! answered, the line is empty at the end, and the log holds of each run what it holds there.
//!
//! The hooks are those of three sessions that folded, of one that stands and of three that nobody knows at first:
//! prompts, now or of the spool since before the session folded, ends, starts, and hooks that give the log nothing.
//! Between them the read of a session ends, the next job that brings one back fails, or the tick folds what may
//! fold again. A third of the orders end with the stop of the daemon, while the reads that are left go on, and in a
//! fifth the system starts no thread.

use std::collections::BTreeMap;
use std::sync::atomic::Ordering;

use serde_json::Value;

use super::super::super::lock;
use super::super::apart::{PROMPTED, draws, late, waits_for};
use super::super::before::of_the_step;
use super::super::{Stamp, texts};
use super::{Gate, Hooks, Returning, WAIT, answer, id_of, its_queue, start_of, stop_of, with};
use crate::daemon::listen::tick_of_the_ends;

/// How many orders are drawn.
const ORDERS: usize = 12;

/// How many reads of an order wait each at a gate of its own. A later one ends at once.
const GATES: usize = 16;

/// What comes in a drawn order.
#[derive(Clone, Debug)]
enum Comes {
    /// A hook, with its stamp.
    Hook(Stamp, String),
    /// The read of the number ends, or ends at once when it comes.
    Reads(usize),
    /// The next read of events by a job of the writer fails, and that job with it.
    Fails,
    /// The tick of the ends, which folds what may fold.
    Tick,
    /// Every hook so far looked at its session.
    Looked,
}

/// The hook of an order after `n` others, of the session `of` those that may come, at the `point` drawn.
fn hook_of(returning: &Returning, n: usize, of: usize, point: usize) -> Comes {
    let hooks = returning.sessions.get(of).unwrap_or(&returning.sessions[0]);
    let session = match of {
        0..3 => id_of(hooks),
        3 | 4 => "another".to_owned(),
        _ => format!("new-{of}"),
    };
    let (stamp, prompt) = match point {
        4 if of < 3 => returning.old(of, n),
        _ => late(&returning.bench, hooks, n),
    };
    let input = match point {
        0 => start_of(&session),
        1 | 2 => {
            let end = hooks.iter().find(|(_, input)| input.contains("SessionEnd"));
            end.expect("the session has an end").1.clone()
        }
        3 => with(&prompt, "hook_event_name", "Notification"),
        _ => prompt,
    };
    Comes::Hook(stamp, with(&input, "session_id", &session))
}

/// The order `n`.
fn order(returning: &Returning, n: usize) -> Vec<Comes> {
    let mut draw = draws(n);
    let mut closed: Vec<usize> = (0..GATES).collect();
    let (mut order, mut hooks) = (Vec::new(), 0);
    if draw(2) == 0 {
        order.push(Comes::Fails);
    }
    // The first session comes back at the begin, so that the rest finds a line.
    let (mut of, mut point) = (0, 7);
    for _ in 0..8 + draw(8) {
        order.push(hook_of(returning, hooks, of, point));
        hooks += 1;
        // Often a session starts again right behind its end.
        if (1..3).contains(&point) && draw(2) == 0 {
            order.push(hook_of(returning, hooks, of, 0));
            hooks += 1;
        }
        if draw(2) == 0 {
            order.push(Comes::Looked);
        }
        match draw(10) {
            0 => order.push(Comes::Tick),
            1 => order.push(Comes::Fails),
            2 | 3 => order.push(Comes::Reads(closed.remove(draw(3)))),
            _ => {}
        }
        (of, point) = (draw(8), draw(8));
    }
    order
}

/// What the hooks wrote into the log of each run, in its order.
fn by_run(returning: &Returning) -> BTreeMap<String, Vec<String>> {
    let mut runs = BTreeMap::<_, Vec<_>>::new();
    for text in texts(&lock(&returning.hub)) {
        let event: Value = serde_json::from_str(&text).expect("an event");
        if event["source"] == "hook" {
            let run = event["run"].as_str().expect("the run of a hook").to_owned();
            runs.entry(run).or_default().push(text);
        }
    }
    runs
}

/// The sessions of an order, whose hooks fold with them or never fold.
fn sessions(folds: bool) -> (Vec<Hooks>, bool) {
    (PROMPTED.map(of_the_step).into(), folds)
}

#[test]
fn drawn_orders_leave_no_hook_and_no_order_of_a_run() {
    let ticks = tokio::runtime::Runtime::new().expect("a runtime of the test");
    for n in 0..ORDERS {
        let (returning, running) =
            Returning::beside("fold-line-drawn", sessions(true), its_queue, |_| {});
        if n % 5 == 4 {
            returning.line().starts_no_thread();
        }
        let (gates, _read) = Gate::before_the_first::<GATES>(&returning.hub);
        let order = order(&returning, n);
        let mut answers = Vec::new();
        for comes in &order {
            match comes {
                Comes::Hook(stamp, input) => {
                    let waiting = waits_for(&returning.hub, stamp, input);
                    answers.push(((stamp, input), answer(&returning.hub, waiting)));
                }
                Comes::Reads(read) => gates[*read].open(),
                Comes::Fails => returning.noted.fails_a_job.store(true, Ordering::SeqCst),
                Comes::Tick => {
                    let _ = ticks.block_on(tick_of_the_ends(&returning.hub));
                }
                Comes::Looked => returning.looked(),
            }
        }
        if n % 3 == 2 {
            let stop = stop_of(&returning).recv_timeout(WAIT);
            assert_eq!(stop, Ok(()), "order {n}: the stop goes on: {order:#?}");
        } else {
            for gate in &gates {
                gate.open();
            }
        }
        let taken: Vec<_> = (answers.into_iter())
            .filter_map(|(hook, answer)| match answer.recv_timeout(WAIT) {
                Ok(status) => (status == 200).then_some(hook),
                Err(_) => panic!(
                    "order {n}: a hook has no answer, and {} wait: Line::serve in \
                     crates/hive/src/daemon/hub/fold/line.rs: {hook:?} of {order:#?}",
                    returning.waiting()
                ),
            })
            .collect();
        for gate in &gates {
            gate.open();
        }
        assert_eq!(returning.waiting(), 0, "order {n}: the line is empty");
        let _ = running.stop().expect("the writer stops");
        let (whole, running) =
            Returning::beside("fold-line-whole", sessions(false), its_queue, |_| {});
        for (stamp, input) in taken {
            let waiting = waits_for(&whole.hub, stamp, input);
            assert_eq!(answer(&whole.hub, waiting).recv_timeout(WAIT), Ok(200));
        }
        let _ = running.stop().expect("the writer stops");
        let (runs, whole) = (by_run(&returning), by_run(&whole));
        for (run, texts) in &whole {
            assert_eq!(
                runs.get(run),
                Some(texts),
                "order {n}: the log holds of {run} what a hub writes that never folds: Look::waits in \
                 crates/hive/src/daemon/hub/fold/line.rs: {order:#?}"
            );
        }
        assert_eq!(runs.len(), whole.len(), "order {n}: no run more");
    }
}
