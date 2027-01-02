// Planning constants of the build plan. Change a number here and run `node plan/render.mjs`.
// Every number that is not measured says so. See docs/plan.md, section 5.

// One unit of size is one change of reviewable size: about 350 added lines, tests included.
export const UNIT_HOURS = 2; // agent-hours per unit

// API-equivalent US dollars per agent-hour, by tier.
// max:      measured. 13 to 15 on the strongest model at maximum effort (docs/examples/content-production.md).
// standard: measured at maximum effort on the mid-priced model (9 to 11). Medium effort is not measured yet.
// deep:     assumed. The strongest model one effort level down.
// fast, bulk: derived from list prices, tripled for slower progress.
export const RATES = { max: 14, deep: 12, standard: 10, fast: 1.5, bulk: 1.5 };
export const TIERS = ["max", "deep", "standard", "fast", "bulk"];

// How a block's agent-hours spread over tiers. The router decides per session. This is the planning share.
export const MIXES = {
  standard: { deep: 0.25, standard: 0.65, fast: 0.1 },
  contract: { deep: 0.7, standard: 0.25, fast: 0.05 },
  critical: { max: 0.4, deep: 0.25, standard: 0.3, fast: 0.05 },
  platform: { deep: 0.35, standard: 0.6, fast: 0.05 },
  ui: { deep: 0.2, standard: 0.65, fast: 0.15 },
  research: { deep: 0.35, standard: 0.5, bulk: 0.15 },
  accept: { deep: 0.5, standard: 0.4, fast: 0.1 },
};

// The range around the likely figure, by how much of the block is unknown.
export const CLASSES = {
  A: { low: 0.7, high: 1.3, says: "code over frozen contracts, tested by replay" },
  B: { low: 0.7, high: 1.6, says: "integration, a surface, or work that differs per operating system" },
  C: { low: 0.6, high: 2.0, says: "depends on a harness's behaviour, real machines, signing or another product" },
};

// An acceptance block also carries the fixes that daily use turns up: this share of its phase's size.
export const FINDINGS_SHARE = 0.15;

// Wall clock of a block: a fixed part (plan, final review, gate) and the tasks spread over its workers.
// Of a unit's two agent-hours about three quarters are a worker's, and a worker is active for about 85 % of
// its wall clock. The rest is waiting for checks. A block that has to be joined with a later one takes joinHours more.
export const WALL = { fixedHours: 1.5, hoursPerUnitPerWorker: 1.8, joinHours: 2 };

// A build day: the hours in which agents run and the person is within reach.
export const DAY_HOURS = 12;

// Widths the calendar is computed for: agents at work at the same time.
export const WIDTHS = [6, 10, 16, 24];

// Profiles: wide while phase 1 is built, where the widest wave is, and narrower after it, when the calendar is set
// by the days each phase has to be in use. The last one is the profile the plan recommends, with speed first (D25).
export const PROFILES = [{ early: 16, width: 10 }, { early: 24, width: 10 }];
export const PROFILE = PROFILES[PROFILES.length - 1];

// `postponed` is the day on which the person postponed a phase. Its blocks, their paths and their tickets
// stay in the plan. The calendar, the waves and the longest chain leave them out, and `just ready` lets no
// block of it start. The person takes a phase up again by a decision of their own, and the mark is then
// taken off here and nowhere else. What comes after a postponed phase is postponed as well.
//
// `builtFromFreeze` is the day on which the person let the blocks of a phase be built before the acceptance that
// they would wait for. Their gate is then the contract freeze. It is about building alone: when the phase is
// switched on, and what its acceptance waits for, are not changed by it.
export const PHASES = [
  { n: 0, name: "Foundations", milestone: "0 · Foundations" },
  { n: 1, name: "See", milestone: "1 · See" },
  { n: 2, name: "Steer", milestone: "2 · Steer" },
  { n: 3, name: "Launch", milestone: "3 · Launch", builtFromFreeze: "2027-01-02" },
  { n: 4, name: "Spread", milestone: "4 · Spread", postponed: "2026-12-24" },
  { n: 5, name: "Know", milestone: "5 · Know", postponed: "2026-12-24" },
];

export const REPO = "roomler/hive";
export const TRIGGER_LABEL = "ready-for-agent";
