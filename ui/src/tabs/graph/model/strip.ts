// The strip of the generations of an agent on its card: one segment for each of its sessions, in
// the order of their generations, each as wide as its share of the time that the sessions span,
// from its start to its end or, for the live one, to the `at` of the answer. A pure function of one
// answer of the tree, so the strip moves only when the tree is asked again.
//
// - The strip holds at most `STRIP_MOST` segments: the latest ones. The generations before them are
//   counted in `left`, and the shares are those of the segments drawn.
// - No segment is narrower than `SEGMENT_LEAST` of a million, so that a short generation stays in
//   sight; the others give up that width in proportion to their own.
// - The shares are whole numbers that add up to a million.
// - An agent with no session or one has no strip: its card says its generation in words alone.
//
// The strip is drawn for the eye and hidden from a reader (`../parts/Strip.vue`); `said` holds the
// same in words, `g10 of 10, 9 rotations`, which the card says.

import type { AgentId, RotationCause, SessionView } from "../../../api/generated.ts";

/** The most segments that a strip draws. */
export const STRIP_MOST = 12;
/** The least share of a segment, of a million. */
export const SEGMENT_LEAST = 40_000;
/** The whole of the shares of a strip. */
export const WHOLE = 1_000_000;

/** One generation on the strip. */
export interface Segment {
  generation: number;
  /** Its share of the width of the strip, of a million. */
  share: number;
  /** Whether its session has not ended. */
  live: boolean;
  /** Why its session began in the place of the one before, or `null` for the first. */
  rotation: RotationCause | null;
}

/** The strip of an agent. */
export interface Strip {
  segments: Segment[];
  /** The generations before the first segment drawn. */
  left: number;
  /** The strip in words: `g10 of 10, 9 rotations`. */
  said: string;
}

/** The shares of `spans` in millionths: each at least `SEGMENT_LEAST`, the rest in proportion to
 * its span, whole numbers that add up to `WHOLE`. */
export function sharesOf(spans: readonly number[]): number[] {
  const n = spans.length;
  if (n === 0) return [];
  const least = Math.min(SEGMENT_LEAST, Math.floor(WHOLE / n));
  const pinned = new Set<number>();
  let exact: number[] = [];
  for (;;) {
    const free = spans.reduce((sum, span, i) => (pinned.has(i) ? sum : sum + Math.max(span, 0)), 0);
    const room = WHOLE - least * pinned.size;
    const others = n - pinned.size;
    exact = spans.map((span, i) => (pinned.has(i) ? least : free > 0 ? (room * Math.max(span, 0)) / free : room / others));
    const under = exact.findIndex((share, i) => !pinned.has(i) && share < least);
    if (under === -1) break;
    for (let i = 0; i < n; i += 1) if (!pinned.has(i) && exact[i]! < least) pinned.add(i);
  }
  // Whole numbers by the largest remainder, the earlier segment first where two remainders are
  // equal, so that the shares add up to the whole and a segment never falls under the least.
  const shares = exact.map((share) => Math.floor(share));
  let rest = WHOLE - shares.reduce((sum, share) => sum + share, 0);
  const order = exact.map((share, i) => ({ i, part: share - Math.floor(share) })).sort((a, b) => b.part - a.part || a.i - b.i);
  for (const { i } of order) {
    if (rest <= 0) break;
    shares[i]! += 1;
    rest -= 1;
  }
  return shares;
}

/** The title of a generation, `g2, after a rotation for context`, which the strip and the timeline
 * of the open card (`./inside.ts`) both give it. */
export function generationTitle(generation: string, rotation: string | null): string {
  return rotation === null ? generation : `${generation}, after a rotation for ${rotation}`;
}

/** The strip of `agent` from the sessions of one answer given at `at`, or `null` where the agent
 * has fewer than two sessions. */
export function stripOf(sessions: readonly SessionView[], agent: AgentId, at: string): Strip | null {
  const own = sessions.filter((one) => one.session.agent === agent).sort((a, b) => a.session.generation - b.session.generation);
  if (own.length < 2) return null;
  const now = Date.parse(at);
  const drawn = own.slice(-STRIP_MOST);
  const spans = drawn.map((one) => {
    const end = one.session.end?.at;
    return Math.max((end === undefined ? now : Date.parse(end)) - Date.parse(one.session.started_at), 0);
  });
  const shares = sharesOf(spans);
  const segments = drawn.map((one, i) => ({
    generation: one.session.generation,
    share: shares[i]!,
    live: one.session.end == null,
    rotation: one.session.rotation ?? null,
  }));
  const last = own.at(-1)!.session.generation;
  const rotations = own.filter((one) => one.session.rotation != null).length;
  return {
    segments,
    left: own.length - drawn.length,
    said: `g${last} of ${own.length}, ${rotations} rotation${rotations === 1 ? "" : "s"}`,
  };
}
