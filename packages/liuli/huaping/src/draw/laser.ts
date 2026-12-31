import { distance } from '../geometry/box.ts';
import type { Point } from '../schema/types.ts';

/** A place on the drawing the laser was at, and when, in ms. */
export interface Beam {
  readonly at: Point;
  readonly time: number;
}
/** What one press draws, the oldest place first. */
export type Trail = readonly Beam[];

/** How long a place stays lit. */
export const LASER_MS = 1000;
/** Across, on screen. */
const WIDTH = 9;

const isLit = (now: number) => ({ time }: Beam) => now - time < LASER_MS;

/** The trails with one more place on the last of them, or on a new one, less what has faded by then. Places nearer than `least` are one. */
export function shone(trails: readonly Trail[], beam: Beam, least: number, isNew = false): readonly Trail[] {
  const lit = trails.map(trail => trail.filter(isLit(beam.time))).filter(trail => trail.length);
  const last = isNew ? undefined : lit.pop();
  if (!last) return [...lit, [beam]];
  const newest = last[last.length - 1];
  return [...lit, distance(newest.at, beam.at) < least ? [...last.slice(0, -1), { at: newest.at, time: beam.time }] : [...last, beam]];
}

/** How wide a place is by now, on screen: it closes as it ages. */
export const widthAt = ({ time }: Beam, now: number): number => WIDTH * Math.max(0, Math.min(1, 1 - (now - time) / LASER_MS));
