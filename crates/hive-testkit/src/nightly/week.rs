//! A busy simulated week of hooks, for the soak of a real daemon.
//!
//! The week is made of the cases of the fake harness ([`crate::fake::claude::case`]), so what the
//! soak posts is what the harness says in each case the kit knows, and a case that a later block
//! adds to the fake enters the week with no change here. Each step of the week is ten minutes of the
//! clock of the stamps from the first time of the week, and each step plays a share of the cases,
//! each as a session of its own, in a folder of one of [`FOLDERS`] invented projects. A hook carries
//! the time of its step and a seed drawn from its place in the week, as a shim stamps it, so a week
//! played twice gives the same events under the same ids.
//!
//! # The clock of the week
//!
//! [`Week::at`] starts the week at [`FROM_MS`], past every time that the kit plays, for what plays
//! it into no clock. A real daemon closes a run and folds a group by its own clock, which reads the
//! time of the system: a week stamped in 2030 lies in its future, so no run of it would close and no
//! group of it would fold. The soak so asks the daemon for its present, the time of its clock at an
//! answer of the API, and plays [`Week::ending_at`] a time before that present: the same week, every
//! hook moved by one span, whose last step ends at that time. The closes and the folds then come at
//! the ticks of the daemon, and no code of the test reads the clock of the system.
//!
//! # A case on the first day
//!
//! [`Week::gathering`] plays the sessions of one case of the whole week on its first day: a step of
//! a later day plays none of them, and a step of the first day plays, after its own sessions, those
//! that the same step of each later day would have played, in the same projects. The week so plays
//! as many sessions of each case, and the same hooks of each, as the week that it gathers. The soak
//! gathers the case whose session ends in nothing, which no rule of a daemon ends within a week
//! played in minutes, so that its sessions stand from the first day and grow nothing after it.
//!
//! The scale says how many sessions a step starts. At scale 1 the week is 1,008 steps of one
//! session, measured to post 8,664 hooks that the store keeps as 12,442 events. The night plays
//! [`NIGHT`], the least scale whose week holds a million events: 11,664 sessions a day, measured on
//! hosted runners to post 702,612 hooks that the store keeps as 1,007,735 events. The lane of the
//! week plays [`WEEK`], twice that. A test reads its scale with [`scale`], from [`SCALE_VAR`], so
//! that the test that runs on a change plays scale 1 in seconds.

use crate::fake::claude::case::{Case, Run, Start};

/// The variable of the environment that names the scale of the week.
pub const SCALE_VAR: &str = "HIVE_SOAK_SCALE";

/// The scale of the night.
pub const NIGHT: u32 = 81;

/// The scale of the lane of the week.
pub const WEEK: u32 = 162;

/// The steps of a week: one every ten minutes for seven days.
pub const STEPS: u32 = 7 * 24 * 6;

/// The steps of a day.
pub const DAY: u32 = 24 * 6;

/// The time between two steps, in milliseconds of the clock of the stamps.
pub const STEP_MS: i64 = 10 * 60 * 1000;

/// The span of a week, from the start of its first step to the end of its last, in milliseconds.
pub const SPAN_MS: i64 = STEPS as i64 * STEP_MS;

/// The first time of the week that [`Week::at`] gives: 2030-01-01T00:00:00.000Z, past every time
/// that the kit plays.
pub const FROM_MS: i64 = 1_893_456_000_000;

/// How many invented projects the sessions of the week work in.
pub const FOLDERS: usize = 12;

/// The invented projects, each a folder under `/work`.
const PROJECTS: [&str; FOLDERS] = [
    "atlas", "beacon", "cedar", "delta", "ember", "fjord", "garnet", "harbour", "iris", "juniper",
    "kestrel", "lumen",
];

/// The configuration folder of the harness that the week names in the paths of its sessions: no
/// file is made there.
const CONFIG: &str = "/home/soak/.claude";

/// The last four bytes of every seed of the week, so that no seed of the week is one that another
/// test of the kit draws from its own counts.
const SEED_TAG: [u8; 4] = *b"week";

/// One hook of the week, as a shim posts it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Hook {
    /// The session of its step that fires it, from 0 to the scale, and on from the scale for the
    /// sessions of a gathered case on the first day ([`Week::sessions`]): the soak posts the hooks
    /// of one session over one connection, in order.
    pub session: u32,
    /// The case that its session plays.
    pub case: Case,
    /// The time of the stamp, in unix milliseconds.
    pub at_ms: i64,
    /// The seed of the stamp.
    pub seed: [u8; 16],
    /// The input of the hook, one line of JSON.
    pub input: String,
}

/// A simulated week at a scale.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Week {
    /// How many sessions a step starts.
    pub scale: u32,
    /// The first time of the week, the start of its first step, in unix milliseconds.
    pub from_ms: i64,
    /// The case whose sessions of the whole week the first day plays ([`Week::gathering`]), or
    /// `None` where each step plays its own.
    pub gathered: Option<Case>,
}

impl Week {
    /// The week at `scale`, at least 1, from [`FROM_MS`].
    pub fn at(scale: u32) -> Self {
        Self {
            scale: scale.max(1),
            from_ms: FROM_MS,
            gathered: None,
        }
    }

    /// The same week, with the sessions of `case` of the whole week played on its first day (the
    /// module doc, A case on the first day): a step of a later day plays none of them, and a step
    /// of the first day plays, after its own sessions, those of the same step of each later day.
    pub fn gathering(self, case: Case) -> Self {
        Self {
            gathered: Some(case),
            ..self
        }
    }

    /// The same week, moved so that its last step ends at `present_ms`, in unix milliseconds: each
    /// hook keeps its session, its case, its seed and its input, and its time moves by one span, so
    /// that every hook of the week lies before `present_ms`.
    pub fn ending_at(self, present_ms: i64) -> Self {
        Self {
            from_ms: present_ms - SPAN_MS,
            ..self
        }
    }

    /// The end of the week's last step, in unix milliseconds: no hook of the week is stamped at it
    /// or after it.
    pub fn ends_ms(&self) -> i64 {
        self.from_ms + SPAN_MS
    }

    /// The start of the step `step`, in unix milliseconds.
    pub fn step_from_ms(&self, step: u32) -> i64 {
        self.from_ms + i64::from(step) * STEP_MS
    }

    /// The harness's id of the session `session` of the step `step`.
    pub fn session_of(step: u32, session: u32) -> String {
        format!("week-{step}-{session}")
    }

    /// The sessions that the step `step` plays, in order: the number of each in its step, its
    /// case and its project. The case and the project of a session come from its place in the week,
    /// the steps before it times the scale and its number. A week that gathers a case
    /// ([`Week::gathering`]) plays none of its sessions after the first day, and plays them on the
    /// first day after the step's own sessions, numbered on from the scale, each with the case and
    /// the project of its place in the later step.
    pub fn sessions(&self, step: u32) -> Vec<(u32, Case)> {
        self.placed(step)
            .into_iter()
            .map(|(session, case, _)| (session, case))
            .collect()
    }

    /// The sessions of the step `step` with the project of each ([`Week::sessions`]).
    fn placed(&self, step: u32) -> Vec<(u32, Case, &'static str)> {
        let cases: Vec<Case> = Case::all().collect();
        let at = |step: u32, session: u32| {
            let place = u64::from(step) * u64::from(self.scale) + u64::from(session);
            (
                cases[usize::try_from(place % cases.len() as u64).expect("a place")],
                PROJECTS[usize::try_from(place % FOLDERS as u64).expect("a place")],
            )
        };
        let mut placed = Vec::new();
        for session in 0..self.scale {
            let (case, project) = at(step, session);
            if step < DAY || self.gathered != Some(case) {
                placed.push((session, case, project));
            }
        }
        if let Some(gathered) = self.gathered
            && step < DAY
        {
            let mut next = self.scale;
            for later in (step + DAY..STEPS).step_by(DAY as usize) {
                for session in 0..self.scale {
                    let (case, project) = at(later, session);
                    if case == gathered {
                        placed.push((next, case, project));
                        next += 1;
                    }
                }
            }
        }
        placed
    }

    /// The hooks of the step `step`, in the order in which they are posted: the sessions of the
    /// step one after the other ([`Week::sessions`]), each with the points of its case in the order
    /// in which they arrive. The `n`th hook of the step is stamped `n` milliseconds after the start
    /// of the step.
    pub fn step(&self, step: u32) -> Vec<Hook> {
        let mut hooks = Vec::new();
        let mut n: u32 = 0;
        for (session, case, project) in self.placed(step) {
            let run = Run::at(
                &Self::session_of(step, session),
                Start::New,
                false,
                &format!("/work/{project}"),
                CONFIG,
            );
            for fired in case.points(&run) {
                let mut seed = [0; 16];
                seed[..4].copy_from_slice(&step.to_be_bytes());
                seed[4..8].copy_from_slice(&session.to_be_bytes());
                seed[8..12].copy_from_slice(&n.to_be_bytes());
                seed[12..].copy_from_slice(&SEED_TAG);
                hooks.push(Hook {
                    session,
                    case,
                    at_ms: self.step_from_ms(step) + i64::from(n),
                    seed,
                    input: fired.input,
                });
                n += 1;
            }
        }
        hooks
    }

    /// Whether `step` is the last step of a day: the soak measures there.
    pub fn ends_a_day(step: u32) -> bool {
        (step + 1).is_multiple_of(DAY)
    }
}

/// The scale that [`SCALE_VAR`] names, or 1 where it names none.
pub fn scale() -> u32 {
    scale_of(std::env::var(SCALE_VAR).ok().as_deref())
}

/// The scale of a value of [`SCALE_VAR`]: a whole number from 1, and 1 for anything else.
fn scale_of(named: Option<&str>) -> u32 {
    named
        .and_then(|named| named.trim().parse().ok())
        .filter(|scale| *scale >= 1)
        .unwrap_or(1)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::{DAY, FROM_MS, SPAN_MS, STEP_MS, STEPS, Week, scale_of};
    use crate::fake::claude::case::Case;

    #[test]
    fn a_week_played_twice_is_the_same_hooks() {
        let (first, again) = (Week::at(3), Week::at(3));
        for step in [0, 1, DAY - 1, DAY, STEPS - 1] {
            assert_eq!(first.step(step), again.step(step), "the step {step}");
        }
        assert_ne!(first.step(0), first.step(1), "two steps play two sessions");
    }

    #[test]
    fn every_case_of_the_fake_is_played_in_a_day() {
        let week = Week::at(1);
        let played: BTreeSet<&str> = (0..DAY)
            .flat_map(|step| week.step(step))
            .map(|hook| hook.case.name())
            .collect();
        let every: BTreeSet<&str> = Case::all().map(Case::name).collect();
        assert_eq!(played, every);
    }

    #[test]
    fn no_two_hooks_of_a_week_share_a_seed() {
        let week = Week::at(2);
        let mut seeds = BTreeSet::new();
        let mut stamps = BTreeSet::new();
        let mut hooks = 0;
        for step in 0..STEPS {
            for hook in week.step(step) {
                hooks += 1;
                assert!(seeds.insert(hook.seed), "a seed given twice: {hook:?}");
                assert!(stamps.insert(hook.at_ms), "a time given twice: {hook:?}");
            }
        }
        assert!(
            hooks > STEPS as usize * 2,
            "every session fires hooks: {hooks}"
        );
    }

    #[test]
    fn the_scale_multiplies_the_sessions_and_not_the_steps() {
        for scale in [1, 3] {
            let week = Week::at(scale);
            let mut sessions = BTreeSet::new();
            for step in 0..DAY {
                let hooks = week.step(step);
                let first = FROM_MS + i64::from(step) * STEP_MS;
                assert!(
                    hooks
                        .iter()
                        .all(|hook| (first..first + STEP_MS).contains(&hook.at_ms)),
                    "the hooks of a step lie within its ten minutes"
                );
                sessions.extend(hooks.iter().map(|hook| (step, hook.session)));
                for hook in &hooks {
                    let id = Week::session_of(step, hook.session);
                    assert!(hook.input.contains(&id), "{id} fires {}", hook.input);
                }
            }
            assert_eq!(sessions.len(), (DAY * scale) as usize, "at scale {scale}");
        }
        assert_eq!(
            Week::at(0),
            Week::at(1),
            "a week has a session a step at least"
        );
    }

    #[test]
    fn a_week_ending_at_a_present_ends_there_and_is_the_same_week_moved() {
        // An invented present, on the first day of 2027.
        let present = 1_798_800_000_000 + 12_345;
        let (first, moved) = (Week::at(2), Week::at(2).ending_at(present));
        assert_eq!(moved.ends_ms(), present, "the week ends at the present");
        assert_eq!(moved.from_ms, present - SPAN_MS);
        assert_eq!(
            first.ends_ms(),
            FROM_MS + SPAN_MS,
            "an unmoved week ends a week after 2030"
        );
        let shift = moved.from_ms - FROM_MS;
        let mut last = i64::MIN;
        for step in 0..STEPS {
            let (hooks, moved_hooks) = (first.step(step), moved.step(step));
            assert_eq!(hooks.len(), moved_hooks.len(), "the step {step}");
            for (hook, moved_hook) in hooks.into_iter().zip(moved_hooks) {
                assert_eq!(
                    moved_hook.at_ms,
                    hook.at_ms + shift,
                    "a hook moves by one span"
                );
                assert!(moved_hook.at_ms < present, "a hook lies before the present");
                last = last.max(moved_hook.at_ms);
                assert_eq!(
                    super::Hook {
                        at_ms: hook.at_ms,
                        ..moved_hook
                    },
                    hook,
                    "a hook keeps its session, its case, its seed and its input"
                );
            }
        }
        assert!(
            last >= present - STEP_MS,
            "the last hook lies in the last ten minutes before the present: {last}"
        );
        assert_eq!(
            Week::at(2).ending_at(present),
            moved,
            "the same seed gives the same week"
        );
        assert_eq!(
            moved.ending_at(FROM_MS + SPAN_MS),
            first,
            "a week moved back is the week"
        );
    }

    /// A week that gathers a case plays as many sessions of each case, and as many hooks, as the
    /// week that it gathers, plays none of the gathered case after the first day, and gives each
    /// hook a seed and a time of its own within the ten minutes of its step, and each session a
    /// number of its own in its step, which its id names.
    #[test]
    fn a_week_that_gathers_a_case_plays_it_on_the_first_day_alone_and_as_often() {
        let gathered = Case::TreeEnded;
        let count = |week: &Week| {
            let mut cases = std::collections::BTreeMap::<&str, usize>::new();
            let mut hooks = 0;
            for step in 0..STEPS {
                for (_, case) in week.sessions(step) {
                    *cases.entry(case.name()).or_default() += 1;
                }
                hooks += week.step(step).len();
            }
            (cases, hooks)
        };
        for scale in [1, 3] {
            let (week, first) = (Week::at(scale), Week::at(scale).gathering(gathered));
            assert_eq!(week.gathered, None);
            assert_eq!(first.ending_at(FROM_MS).gathered, Some(gathered));
            let (cases, hooks) = count(&week);
            assert_eq!(count(&first), (cases.clone(), hooks), "at scale {scale}");
            let (mut seeds, mut stamps, mut numbers) =
                (BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
            let mut on_the_first_day = 0;
            for step in 0..STEPS {
                let sessions = first.sessions(step);
                let of_the_case = sessions
                    .iter()
                    .filter(|(_, case)| *case == gathered)
                    .count();
                if step < DAY {
                    on_the_first_day += of_the_case;
                } else {
                    assert_eq!(of_the_case, 0, "the step {step} plays none of the case");
                    assert_eq!(
                        sessions,
                        week.sessions(step)
                            .into_iter()
                            .filter(|(_, case)| *case != gathered)
                            .collect::<Vec<_>>(),
                        "a later step plays its own sessions but the case"
                    );
                }
                let from = first.step_from_ms(step);
                for hook in first.step(step) {
                    assert!(seeds.insert(hook.seed), "a seed given twice: {hook:?}");
                    assert!(stamps.insert(hook.at_ms), "a time given twice: {hook:?}");
                    assert!((from..from + STEP_MS).contains(&hook.at_ms), "{hook:?}");
                    let id = Week::session_of(step, hook.session);
                    assert!(hook.input.contains(&id), "{id} fires {}", hook.input);
                }
                numbers.extend(sessions.iter().map(|(session, _)| (step, *session)));
            }
            assert_eq!(on_the_first_day, cases[gathered.name()], "at scale {scale}");
            assert_eq!(
                numbers.len(),
                cases.values().sum::<usize>(),
                "each session has a number of its own in its step"
            );
        }
    }

    #[test]
    fn the_scale_is_a_whole_number_from_one() {
        assert_eq!(scale_of(None), 1);
        assert_eq!(scale_of(Some("16")), 16);
        assert_eq!(scale_of(Some(" 64 ")), 64);
        assert_eq!(scale_of(Some("0")), 1);
        assert_eq!(scale_of(Some("many")), 1);
    }
}
