import { type Box, boundsOf, isLinear, overlaps, union } from '../geometry/box.ts';
import type { DrawingElement } from '../schema/types.ts';

/** A line across the drawing at what a moved edge lined up with. */
export interface Guide {
  readonly axis: 'x' | 'y';
  readonly at: number;
  readonly from: number;
  readonly to: number;
  /** It marks a space, whose width is told. */
  readonly isSpace?: boolean;
}

export interface Snapped {
  readonly dx: number;
  readonly dy: number;
  readonly guides: readonly Guide[];
}

const lines = (box: Box, axis: 'x' | 'y') => (axis === 'x' ? [box.x, box.x + box.width / 2, box.x + box.width] : [box.y, box.y + box.height / 2, box.y + box.height]);

let last: { readonly elements: readonly DrawingElement[]; readonly moved: ReadonlySet<string>; readonly view?: Box; readonly targets: readonly Box[] } | null = null;

/** The boxes a moved selection lines up with: those in `view`, as nobody means to line up with what they cannot see. */
export function snapTargets(elements: readonly DrawingElement[], moved: ReadonlySet<string>, view?: Box): readonly Box[] {
  // Asked again with every step of a gesture, with only the pointer elsewhere.
  if (last && last.elements === elements && last.moved === moved && last.view?.x === view?.x && last.view?.y === view?.y && last.view?.width === view?.width && last.view?.height === view?.height) return last.targets;
  const targets = elements.filter(element => !element.isDeleted && !moved.has(element.id) && !isLinear(element) && element.type !== 'freedraw' && !(element.type === 'text' && element.containerId)).map(boundsOf).filter(box => !view || overlaps(view, box));
  last = { elements, moved, view, targets };
  return targets;
}

/** More neighbors than this are too many to look for even spaces between. */
const MOST_SPACED = 60;

/** How to move `box` so that the space beside it is the one there is between two others in its row or column. */
function evened(box: Box, targets: readonly Box[], axis: 'x' | 'y', reach: number): { readonly by: number; readonly guides: readonly Guide[] } | null {
  const [size, cross, thick] = axis === 'x' ? (['width', 'y', 'height'] as const) : (['height', 'x', 'width'] as const);
  const row = targets.filter(target => target[cross] < box[cross] + box[thick] && target[cross] + target[thick] > box[cross]).sort((a, b) => a[axis] - b[axis]);
  if (row.length < 2 || row.length > MOST_SPACED) return null;
  const end = (target: Box) => target[axis] + target[size];
  let best: { by: number; spaces: [number, number][] } | null = null;
  const offer = (at: number, spaces: [number, number][]) => {
    const by = at - box[axis];
    if (Math.abs(by) < Math.abs(best?.by ?? reach)) best = { by, spaces };
  };
  row.slice(1).forEach((b, i) => {
    const a = row[i];
    const space = b[axis] - end(a);
    if (space <= 0) return;
    offer(end(b) + space, [[end(a), b[axis]], [end(b), end(b) + space]]);
    offer(a[axis] - space - box[size], [[a[axis] - space, a[axis]], [end(a), b[axis]]]);
    const left = (space - box[size]) / 2;
    if (left > 0) offer(end(a) + left, [[end(a), end(a) + left], [b[axis] - left, b[axis]]]);
  });
  if (!best) return null;
  const { by, spaces } = best as { by: number; spaces: [number, number][] };
  const middle = box[cross] + box[thick] / 2;
  return { by, guides: spaces.map(([from, to]) => ({ axis: axis === 'x' ? 'y' : 'x', at: middle, from, to, isSpace: true })) };
}

/** How much further to move `box` so that an edge or its middle lines up with another's within `reach`. */
export function snapped(box: Box, targets: readonly Box[], reach: number): Snapped {
  const nudge = (axis: 'x' | 'y') => {
    let best = reach;
    let by = 0;
    for (const target of targets)
      for (const to of lines(target, axis))
        for (const from of lines(box, axis))
          if (Math.abs(to - from) < best) {
            best = Math.abs(to - from);
            by = to - from;
          }
    return best < reach ? by : null;
  };
  const [dx, dy] = [nudge('x'), nudge('y')];
  const at: Box = { ...box, x: box.x + (dx ?? 0), y: box.y + (dy ?? 0) };
  const guidesOn = (axis: 'x' | 'y'): Guide[] =>
    lines(at, axis).flatMap(line => {
      const met = targets.filter(target => lines(target, axis).some(other => Math.abs(other - line) < 0.01));
      if (!met.length) return [];
      const span = union([at, ...met])!;
      return [{ axis, at: line, from: axis === 'x' ? span.y : span.x, to: axis === 'x' ? span.y + span.height : span.x + span.width }];
    });
  // An edge comes first; where none is near, an even space.
  const [across, down] = [dx === null ? evened(at, targets, 'x', reach) : null, dy === null ? evened(at, targets, 'y', reach) : null];
  return {
    dx: dx ?? across?.by ?? 0, dy: dy ?? down?.by ?? 0,
    guides: [...(dx === null ? (across?.guides ?? []) : guidesOn('x')), ...(dy === null ? (down?.guides ?? []) : guidesOn('y'))],
  };
}
