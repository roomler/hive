//! The fault proxy: a bad connection between two processes.
//!
//! It stands on a link between two programs and delays, drops, repeats and reorders the messages
//! of that link. It never invents one: whatever it delivers is, byte for byte, a message that it
//! was given.
//!
//! # The unit of a message
//!
//! A fault applies to a whole message and never to a part of one. What a message is depends on the
//! link ([`link`]):
//!
//! | Link | Between | One message |
//! |---|---|---|
//! | [`link::Http`] | a harness or a shim and the server that takes its hooks; a harness and the receiver of its telemetry | one request, from its first byte to the last of its body. Its answer goes back untouched |
//! | [`link::Lines`] | a harness and the reader of its stream; a harness and its transcript file | one line with its line feed |
//!
//! # The faults
//!
//! A fault is decided before the play, for the number of a message on its link ([`Faults`]), and
//! nothing that happens while the play runs changes it. A time of a fault is a time of the play's
//! clock.
//!
//! The number of a message is its place on its link: on [`link::Lines`] its place in the stream,
//! and on [`link::Http`] the place of its connection among those that reached the proxy, whatever
//! order their bytes came in. So a play whose messages on each link are sent one after another is
//! the same play on every run and on every system, where on an HTTP link each is sent once the
//! proxy took the one before ([`link::Http::taken_within`]). The connect of a client can return
//! before its connection reaches the proxy, so where two clients of one HTTP link connect at the
//! same time, or one right after the other, which of them reaches the proxy first is up to the
//! system, and their numbers, with their faults, can change places from one run to the next: under
//! the whole kit on Linux, a connection made right after another reached the proxy first.
//!
//! The order in which a link delivers its messages follows from its plan and the numbers of its
//! messages alone. A stall holds messages back and never moves one past another, so the times of
//! the play decide when a message comes and never where it comes in the order.
//!
//! The core ([`Core`]) is a value with no socket: a message goes in and the messages to deliver
//! now come out. The links carry what it says. The property tests hold the core, and one test for
//! each link holds that the link delivers what the core says, whole.

pub mod link;

use std::collections::BTreeMap;

/// One message of a link, whole.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Unit(pub Vec<u8>);

/// What happens to one message.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fault {
    /// It is delivered, once, in its place.
    Pass,
    /// It is not delivered. A request on [`link::Http`] gets what [`link::Dropped`] says.
    Drop,
    /// It is delivered in its place, and this many times more right after.
    Repeat(u8),
    /// It is held until this many later messages of the link were taken, whatever their own
    /// faults, and is delivered in the place of the last of them, right after what that one
    /// delivers there; or at the end of the link where fewer come. `After(0)` passes.
    After(u8),
    /// It and every later message of the link wait until the clock of the play has moved this
    /// many milliseconds on from the time the link took it. Their order is kept. A stall that
    /// begins while another holds ends with the later of the two.
    Stall(u64),
}

/// The fault of each message of one link, by its number from 1 on. A message that the plan does
/// not name passes.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Faults(pub BTreeMap<u64, Fault>);

impl Faults {
    /// The fault of the message of this number.
    pub fn of(&self, number: u64) -> Fault {
        self.0.get(&number).copied().unwrap_or(Fault::Pass)
    }
}

/// The core of the proxy for one direction of one link.
pub struct Core {
    order: Order<Unit>,
}

impl Core {
    /// A core with these faults.
    pub fn new(faults: Faults) -> Self {
        Self {
            order: Order::new(faults),
        }
    }

    /// Takes the next message of the link at this time of the play's clock, and gives the
    /// messages to deliver now, in their order: first what a stall held and is due at this time,
    /// then what this message delivers in its place.
    pub fn take(&mut self, unit: Unit, now_ms: i64) -> Vec<Unit> {
        self.order.take(unit, now_ms)
    }

    /// The clock of the play moved: gives the messages that a stall held and that are due now.
    pub fn moved(&mut self, now_ms: i64) -> Vec<Unit> {
        self.order.moved(now_ms)
    }

    /// The link ends: gives every message that is still held, first what a stall holds and then
    /// each message that [`Fault::After`] holds, each in the order that it was taken.
    pub fn end(&mut self) -> Vec<Unit> {
        self.order.end()
    }
}

/// The order of one link over any value that stands for a message: [`Core`] keeps the units
/// themselves, and [`link::Http`] the numbers of its requests, whose clients wait for their
/// answers. Both are the one order of this type.
pub(crate) struct Order<T> {
    faults: Faults,
    /// How many messages the link took.
    taken: u64,
    /// The messages that [`Fault::After`] holds, in the order that they were taken, each with the
    /// count of later messages that still have to be taken before it goes.
    held: Vec<(u64, T)>,
    /// The time until which a stall holds every message, while one holds.
    stalled_until_ms: Option<i64>,
    /// What a stall holds, in the order to deliver. It is empty where no stall holds.
    waiting: Vec<T>,
}

impl<T: Clone> Order<T> {
    pub(crate) fn new(faults: Faults) -> Self {
        Self {
            faults,
            taken: 0,
            held: Vec::new(),
            stalled_until_ms: None,
            waiting: Vec::new(),
        }
    }

    /// How many messages the link took: the number of the next is one more.
    pub(crate) fn taken(&self) -> u64 {
        self.taken
    }

    /// The fault of the message of this number.
    pub(crate) fn fault(&self, number: u64) -> Fault {
        self.faults.of(number)
    }

    /// Whether a stall holds messages that only a move of the clock lets go.
    pub(crate) fn stalled(&self) -> bool {
        self.stalled_until_ms.is_some()
    }

    pub(crate) fn take(&mut self, message: T, now_ms: i64) -> Vec<T> {
        let mut now = self.moved(now_ms);
        self.taken += 1;
        let fault = self.fault(self.taken);
        // What this message delivers in its place: itself as its fault says, and then each held
        // message whose last later message this one is, in the order that they were taken.
        let mut placed = Vec::new();
        let mut late = None;
        match fault {
            Fault::Pass | Fault::After(0) => placed.push(message),
            Fault::Drop => {}
            Fault::Repeat(more) => {
                placed.extend(std::iter::repeat_n(message, usize::from(more) + 1));
            }
            Fault::After(later) => late = Some((u64::from(later), message)),
            Fault::Stall(ms) => {
                let until = now_ms.saturating_add(i64::try_from(ms).unwrap_or(i64::MAX));
                self.stalled_until_ms = Some(self.stalled_until_ms.map_or(until, |t| t.max(until)));
                placed.push(message);
            }
        }
        // This message is one later message more for each that is held, and never for itself.
        let mut still = Vec::with_capacity(self.held.len());
        for (left, held) in self.held.drain(..) {
            if left <= 1 {
                placed.push(held);
            } else {
                still.push((left - 1, held));
            }
        }
        self.held = still;
        if let Some(late) = late {
            self.held.push(late);
        }
        match self.stalled_until_ms {
            Some(until) if now_ms < until => self.waiting.extend(placed),
            _ => {
                self.stalled_until_ms = None;
                now.extend(placed);
            }
        }
        now
    }

    pub(crate) fn moved(&mut self, now_ms: i64) -> Vec<T> {
        match self.stalled_until_ms {
            Some(until) if now_ms >= until => {
                self.stalled_until_ms = None;
                std::mem::take(&mut self.waiting)
            }
            _ => Vec::new(),
        }
    }

    pub(crate) fn end(&mut self) -> Vec<T> {
        self.stalled_until_ms = None;
        let mut last = std::mem::take(&mut self.waiting);
        last.extend(self.held.drain(..).map(|(_, held)| held));
        last
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use hive_core::strategy::config;
    use proptest::collection::vec;
    use proptest::prelude::*;

    use super::*;

    /// One call of a play of the core: a message taken at a time, a move of the clock to a time,
    /// or the end of the link.
    #[derive(Clone, Debug)]
    enum Call {
        Take(usize, i64),
        Moved(i64),
        End,
    }

    /// What one play of the core gave: each call with the messages it delivered, by the index of
    /// the message among those taken.
    #[derive(Debug)]
    struct Played {
        calls: Vec<(Call, Vec<usize>)>,
    }

    impl Played {
        /// Every delivery in its order.
        fn delivered(&self) -> Vec<usize> {
            self.calls
                .iter()
                .flat_map(|(_, given)| given.iter().copied())
                .collect()
        }
    }

    /// Any fault, each of them often.
    fn fault() -> impl Strategy<Value = Fault> {
        prop_oneof![
            Just(Fault::Pass),
            Just(Fault::Drop),
            (0..4_u8).prop_map(Fault::Repeat),
            (0..6_u8).prop_map(Fault::After),
            stall(),
        ]
    }

    /// Any stall: of any length, and often of whole tenths of a second, which the moves of the
    /// clock of [`plan`] meet exactly and miss by one millisecond.
    fn stall() -> impl Strategy<Value = Fault> {
        prop_oneof![0..3_000_u64, (0..30_u64).prop_map(|tenths| tenths * 100)]
            .prop_map(Fault::Stall)
    }

    /// A move of the clock between two calls: of any length, back as well where `forward` does
    /// not say otherwise, and often of whole tenths of a second or one millisecond short of them,
    /// so that a call lands on the end of a stall and on the millisecond before it.
    fn step(forward: bool) -> BoxedStrategy<i64> {
        let back = if forward { 0 } else { -800 };
        prop_oneof![
            back..1_500_i64,
            (0..16_i64).prop_map(|tenths| tenths * 100),
            (1..16_i64).prop_map(|tenths| tenths * 100 - 1),
        ]
        .boxed()
    }

    /// The faults of up to `most` messages, each named or not.
    fn faults_of(fault: BoxedStrategy<Fault>, most: usize) -> impl Strategy<Value = Faults> {
        vec(proptest::option::of(fault), most).prop_map(|each| {
            Faults(
                each.into_iter()
                    .zip(1_u64..)
                    .filter_map(|(fault, number)| fault.map(|fault| (number, fault)))
                    .collect(),
            )
        })
    }

    /// A play: how many messages, the faults, and the moves of the clock between two calls, which
    /// go forward only where `forward` says so and may go back otherwise. Between two takes the
    /// clock may also move on its own, a call of [`Core::moved`].
    fn plan(
        fault: BoxedStrategy<Fault>,
        forward: bool,
    ) -> impl Strategy<Value = (Faults, Vec<Call>)> {
        (1..14_usize).prop_flat_map(move |count| {
            (
                faults_of(fault.clone(), count),
                vec((step(forward), proptest::bool::ANY, step(forward)), count),
            )
                .prop_map(move |(faults, moves)| {
                    let mut now = 1_000_000_i64;
                    let mut calls = Vec::new();
                    for (index, (step, alone, after)) in moves.into_iter().enumerate() {
                        now += step;
                        calls.push(Call::Take(index, now));
                        if alone {
                            now += after;
                            calls.push(Call::Moved(now));
                        }
                    }
                    calls.push(Call::End);
                    (faults, calls)
                })
        })
    }

    /// Plays the calls on a core with these faults, the message of each index being `units[index]`.
    fn play(faults: &Faults, calls: &[Call], units: &[Unit]) -> Result<Played, TestCaseError> {
        let mut core = Core::new(faults.clone());
        let mut played = Vec::new();
        for call in calls {
            let given = match call {
                Call::Take(index, now) => core.take(units[*index].clone(), *now),
                Call::Moved(now) => core.moved(*now),
                Call::End => core.end(),
            };
            let mut indices = Vec::new();
            for unit in given {
                let index = units.iter().position(|taken| *taken == unit).ok_or_else(|| {
                    TestCaseError::fail(format!(
                        "the core delivered {unit:?}, which no message of the link was: look at Order in proxy/mod.rs"
                    ))
                })?;
                indices.push(index);
            }
            played.push((call.clone(), indices));
        }
        Ok(Played { calls: played })
    }

    /// The messages of a play, each different from every other, so that a delivery names its
    /// message.
    fn distinct(calls: &[Call]) -> Vec<Unit> {
        let count = calls
            .iter()
            .filter(|call| matches!(call, Call::Take(..)))
            .count();
        (0..count)
            .map(|index| Unit(format!("message {index}\n").into_bytes()))
            .collect()
    }

    proptest! {
        #![proptest_config(config())]

        /// Every unit that the core delivers is one that it took, byte for byte, and a message
        /// comes at most once more than its repeats, also where several messages are equal.
        #[test]
        fn the_proxy_never_invents_a_message(
            (faults, calls) in plan(fault().boxed(), false),
            bytes in vec(vec(0_u8..4, 0..3), 14),
        ) {
            let units: Vec<Unit> = bytes.into_iter().map(Unit).collect();
            let mut core = Core::new(faults.clone());
            let mut delivered = Vec::new();
            let mut taken = Vec::new();
            for call in &calls {
                delivered.extend(match call {
                    Call::Take(index, now) => {
                        taken.push((index + 1, units[*index].clone()));
                        core.take(units[*index].clone(), *now)
                    }
                    Call::Moved(now) => core.moved(*now),
                    Call::End => core.end(),
                });
            }
            for unit in delivered.iter().collect::<BTreeSet<_>>() {
                let most: usize = taken
                    .iter()
                    .filter(|(_, taken)| taken == unit)
                    .map(|(number, _)| match faults.of(*number as u64) {
                        Fault::Drop => 0,
                        Fault::Repeat(more) => usize::from(more) + 1,
                        _ => 1,
                    })
                    .sum();
                let came = delivered.iter().filter(|given| *given == unit).count();
                prop_assert!(
                    came <= most,
                    "the core delivered {unit:?} {came} times, where the messages that are that unit allow {most} under {faults:?}: look at Order::take in proxy/mod.rs"
                );
            }
        }

        /// With no fault, every message comes alone at the moment it is taken, and nothing is
        /// held for a move of the clock or for the end.
        #[test]
        fn a_proxy_with_no_fault_changes_nothing(
            (_, calls) in plan(Just(Fault::Pass).boxed(), false),
            passes in faults_of(prop_oneof![Just(Fault::Pass), Just(Fault::Repeat(0)), Just(Fault::After(0)), Just(Fault::Stall(0))].boxed(), 14),
        ) {
            for faults in [Faults::default(), passes] {
                let units = distinct(&calls);
                let played = play(&faults, &calls, &units)?;
                for (call, given) in &played.calls {
                    let alone = match call {
                        Call::Take(index, _) => vec![*index],
                        Call::Moved(_) | Call::End => Vec::new(),
                    };
                    prop_assert_eq!(
                        given,
                        &alone,
                        "under {:?}, the call {:?} delivered {:?}: a message with no fault comes alone when it is taken",
                        faults,
                        call,
                        given
                    );
                }
            }
        }

        /// Whatever the faults and however the clock moves, every message that is not dropped
        /// comes by the end of the link, and a dropped one never comes.
        #[test]
        fn what_is_not_dropped_comes_by_the_end((faults, calls) in plan(fault().boxed(), false)) {
            let units = distinct(&calls);
            let delivered = play(&faults, &calls, &units)?.delivered();
            for index in 0..units.len() {
                let dropped = faults.of(index as u64 + 1) == Fault::Drop;
                prop_assert_eq!(
                    delivered.contains(&index),
                    !dropped,
                    "message {} under {:?} came {} times by the end, where every message that is not dropped comes and a dropped one never does: look at Order::end in proxy/mod.rs",
                    index + 1,
                    faults.of(index as u64 + 1),
                    delivered.iter().filter(|given| **given == index).count()
                );
            }
        }

        /// A message under a repeat comes once in its place and that many times more right after
        /// it, whatever holds it, and every other message that comes, comes once.
        #[test]
        fn a_repeat_comes_that_many_times_more((faults, calls) in plan(fault().boxed(), false)) {
            let units = distinct(&calls);
            let delivered = play(&faults, &calls, &units)?.delivered();
            for index in 0..units.len() {
                let times = match faults.of(index as u64 + 1) {
                    Fault::Drop => 0,
                    Fault::Repeat(more) => usize::from(more) + 1,
                    _ => 1,
                };
                let at: Vec<usize> = delivered
                    .iter()
                    .enumerate()
                    .filter(|(_, given)| **given == index)
                    .map(|(at, _)| at)
                    .collect();
                prop_assert_eq!(
                    at.len(),
                    times,
                    "message {} under {:?} came {} times: look at Order::take in proxy/mod.rs",
                    index + 1,
                    faults.of(index as u64 + 1),
                    at.len()
                );
                prop_assert!(
                    at.windows(2).all(|pair| pair[1] == pair[0] + 1),
                    "the repeats of message {} came at {:?} of {:?}, where they come right after it",
                    index + 1,
                    at,
                    delivered
                );
            }
        }

        /// Under stalls the messages come in the order that they were taken, and none comes
        /// before the clock has moved on as far as a stall that holds it says, unless the link
        /// ends first.
        #[test]
        fn a_stall_keeps_the_order(
            (faults, calls) in plan(prop_oneof![Just(Fault::Pass), stall()].boxed(), true),
        ) {
            let units = distinct(&calls);
            let played = play(&faults, &calls, &units)?;
            let delivered = played.delivered();
            prop_assert_eq!(
                &delivered,
                &(0..units.len()).collect::<Vec<_>>(),
                "under {:?} the messages came in another order than they were taken: a stall holds back and never reorders",
                faults
            );
            let taken_at: BTreeMap<usize, i64> = played
                .calls
                .iter()
                .filter_map(|(call, _)| match call {
                    Call::Take(index, now) => Some((*index, *now)),
                    _ => None,
                })
                .collect();
            for (call, given) in &played.calls {
                let now = match call {
                    Call::Take(_, now) | Call::Moved(now) => *now,
                    Call::End => continue,
                };
                for message in given {
                    for (stall, at) in taken_at.range(..=message) {
                        if let Fault::Stall(ms) = faults.of(*stall as u64 + 1) {
                            prop_assert!(
                                now >= at + ms as i64,
                                "message {} came at {now} by {call:?}, before the stall of message {} taken at {at} for {ms} ms ended: look at Order::moved in proxy/mod.rs",
                                message + 1,
                                stall + 1
                            );
                        }
                    }
                }
            }
        }

        /// Under stalls a message comes at the first call, from its own take on, at which the
        /// clock has reached the end of its own stall and of every stall taken before that call,
        /// whether the call takes a message or only moves the clock; and at the end of the link
        /// where no such call comes. So a stall holds no longer than it says, and a move of the
        /// clock alone gives what is due by then.
        #[test]
        fn a_stall_ends_where_it_says(
            (faults, calls) in plan(prop_oneof![Just(Fault::Pass), stall()].boxed(), true),
        ) {
            let units = distinct(&calls);
            let played = play(&faults, &calls, &units)?;
            // The end of the stall that each call begins, where it takes a message under one.
            let ends: Vec<Option<i64>> = calls
                .iter()
                .map(|call| match call {
                    Call::Take(index, now) => match faults.of(*index as u64 + 1) {
                        Fault::Stall(ms) => {
                            Some(now.saturating_add(i64::try_from(ms).unwrap_or(i64::MAX)))
                        }
                        _ => None,
                    },
                    Call::Moved(_) | Call::End => None,
                })
                .collect();
            for index in 0..units.len() {
                let taken = calls
                    .iter()
                    .position(|call| matches!(call, Call::Take(taken, _) if *taken == index))
                    .ok_or_else(|| TestCaseError::fail(format!("message {} is taken by no call", index + 1)))?;
                let due = (taken..calls.len()).find(|&at| match calls[at] {
                    Call::Take(_, now) | Call::Moved(now) => ends[..at]
                        .iter()
                        .chain(std::iter::once(&ends[taken]))
                        .flatten()
                        .all(|end| now >= *end),
                    Call::End => true,
                });
                let came = played.calls.iter().position(|(_, given)| given.contains(&index));
                prop_assert_eq!(
                    came,
                    due,
                    "message {} came by the call {:?}, where the stalls that hold it let it go by the call {:?}, in {:?} under {:?}: look at Order::moved and Order::take in proxy/mod.rs",
                    index + 1,
                    came.map(|at| &calls[at]),
                    due.map(|at| &calls[at]),
                    calls,
                    faults
                );
            }
        }

        /// A message under `After(n)` comes when the nth message after it is taken, right after
        /// what that one delivers there, or at the end of the link where fewer come; and the
        /// messages that no such fault holds keep the order in which they were taken.
        #[test]
        fn a_late_message_comes_after_as_many_later_ones(
            (faults, calls) in plan(prop_oneof![Just(Fault::Pass), (0..6_u8).prop_map(Fault::After)].boxed(), false),
        ) {
            let units = distinct(&calls);
            let played = play(&faults, &calls, &units)?;
            let count = units.len();
            let late = |index: usize| matches!(faults.of(index as u64 + 1), Fault::After(n) if n > 0);
            for index in (0..count).filter(|index| late(*index)) {
                let Fault::After(n) = faults.of(index as u64 + 1) else { continue };
                let last = index + usize::from(n);
                let (call, given) = played
                    .calls
                    .iter()
                    .find(|(_, given)| given.contains(&index))
                    .ok_or_else(|| TestCaseError::fail(format!("message {} never came", index + 1)))?;
                if last < count {
                    prop_assert!(
                        matches!(call, Call::Take(taken, _) if *taken == last),
                        "message {} under After({n}) came by {call:?}, where it comes when message {} is taken: look at Order::take in proxy/mod.rs",
                        index + 1,
                        last + 1
                    );
                    if !late(last) {
                        let mine = given.iter().position(|given| *given == index);
                        let its = given.iter().position(|given| *given == last);
                        prop_assert!(
                            its < mine,
                            "message {} under After({n}) came before message {} in {given:?}, where it comes right after what that one delivers",
                            index + 1,
                            last + 1
                        );
                    }
                } else {
                    prop_assert!(
                        matches!(call, Call::End),
                        "message {} under After({n}) came by {call:?}, where fewer than {n} messages follow it and it comes at the end",
                        index + 1
                    );
                }
            }
            let rest: Vec<usize> = played.delivered().into_iter().filter(|index| !late(*index)).collect();
            prop_assert_eq!(
                rest,
                (0..count).filter(|index| !late(*index)).collect::<Vec<_>>(),
                "the messages that no After holds came in another order than they were taken under {:?}",
                faults
            );
        }
    }
}
