// MIT License; the notice is in NOTICE.md.
import { distance } from '../geometry/box.ts';
import type { Point, StickyNoteElement } from '../schema/types.ts';
import type { NoteDate } from './marks.ts';

function noteStream(seed: number): () => number {
  let value = seed >>> 0;
  return () => {
    value += 0x6d2b79f5;
    let next = value;
    next = Math.imul(next ^ (next >>> 15), next | 1);
    next ^= next + Math.imul(next ^ (next >>> 7), next | 61);
    return ((next ^ (next >>> 14)) >>> 0) / 4294967296;
  };
}

/** Note dates in a language, the system's when none is given. */
export function noteDates(language?: string, timeZone?: string): NoteDate {
  const [long, short] = [false, true].map(isShort => new Intl.DateTimeFormat(language, { timeZone, month: 'short', day: 'numeric', ...(isShort ? {} : { year: 'numeric' }) }));
  return (created, { short: isShort }) => (isShort ? short : long).format(created);
}

export const NOTE_SHADOW = 3;

function toward(from: Point, to: Point, by: number): Point {
  const length = distance(from, to);
  if (!length) return from;
  const share = Math.min(by / length, 1);
  return [from[0] + (to[0] - from[0]) * share, from[1] + (to[1] - from[1]) * share];
}

const n = (value: number) => Math.round(value * 100) / 100;
const at = ([x, y]: Point) => `${n(x)} ${n(y)}`;

/** A note's paper, or the shadow under it: corners a little off, and one lifted on a loosely drawn one. */
export function notePath(note: StickyNoteElement, isShadow: boolean): string {
  const { width, height } = note;
  const offset = isShadow ? NOTE_SHADOW : 0;
  const level = Math.max(0, Math.min(2, Math.round(note.roughness)));
  const side = Math.min(width, height);
  const by = Math.min([0, 1.5, 8][level], side * 0.012);
  const random = noteStream(note.seed + (isShadow ? 1 : 0));
  const off = () => (by ? (random() * 2 - 1) * by : 0);
  const corners = [[0, 0], [width, 0], [width, height], [0, height]].map(([x, y]): Point => [offset + x + off(), offset + y + off()]);
  const radius = note.roundness ? Math.min(side * 0.04, 16) : 0;
  const lifted = note.roughness === 2 ? Math.floor(noteStream(note.seed)() * 4) : -1;
  if (!radius && lifted < 0) return `M${corners.map(at).join('L')}Z`;
  const drawn = corners.map((corner, i): { d: string; end: Point } => {
    const [before, after] = [corners[(i + 3) % 4], corners[(i + 1) % 4]];
    const round = Math.min(radius, distance(corner, before) / 2, distance(corner, after) / 2);
    if (i !== lifted) {
      const end = toward(corner, after, round);
      return { d: `L${at(toward(corner, before, round))}Q${at(corner)} ${at(end)}`, end };
    }
    const reach = Math.min(side * 0.18, 40);
    const lift = Math.min(side * 0.02, 5) * (isShadow ? 0.5 : 1);
    const tip: Point = [corner[0] + (i === 1 || i === 2 ? -lift : lift), corner[1] + (i >= 2 ? -lift : lift)];
    const [start, end] = [toward(corner, before, reach), toward(corner, after, reach)];
    const bend = `Q${at(toward(corner, before, reach / 2))} ${at(toward(tip, start, round))}Q${at(tip)} ${at(toward(tip, end, round))}`;
    return { d: `L${at(start)}${bend}Q${at(toward(corner, after, reach / 2))} ${at(end)}`, end };
  });
  return `M${at(drawn[0].end)}${[1, 2, 3, 0].map(i => drawn[i].d).join('')}Z`;
}
