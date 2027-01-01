import { type ById, type NewEnd, attached, globalPoints, joined, stretched } from '../geometry/binding.ts';
import { type Box, boundsOf, contains, distance, isLinear } from '../geometry/box.ts';
import { ARROW_SIDES } from '../geometry/route.ts';
import type { ArrowElement, DrawingElement, Point } from '../schema/types.ts';
import { type Style, newLinear } from './create.ts';

/** Between a detour and what it goes around. */
const CLEAR = 24;
/** What a corner costs, in length, and an end where another arrow has one already. */
const CORNER = 60;
const TAKEN = 200;

/** Whether the way from `a` to `b` runs through the box, and not just along its edge. */
function isCut({ x, y, width, height }: Box, a: Point, b: Point): boolean {
  let [from, to] = [0, 1];
  for (const [start, by, low, high] of [[a[0], b[0] - a[0], x + 1, x + width - 1], [a[1], b[1] - a[1], y + 1, y + height - 1]]) {
    if (!by) {
      if (start <= low || start >= high) return false;
      continue;
    }
    const [one, other] = [(low - start) / by, (high - start) / by];
    from = Math.max(from, Math.min(one, other));
    to = Math.min(to, Math.max(one, other));
  }
  return from < to;
}

/** What an arrow between two elements should not run through: neither what they stand in nor what stands in them. */
function between(elements: readonly DrawingElement[], ends: readonly DrawingElement[]): Box[] {
  const boxes = ends.map(boundsOf);
  return elements
    .filter(element => !element.isDeleted && !isLinear(element) && element.type !== 'freedraw' && !(element.type === 'text' && element.containerId))
    .map(boundsOf)
    .filter(box => !boxes.some(end => contains(box, end) || contains(end, box)));
}

const cutBy = (run: readonly Point[], boxes: readonly Box[]) => boxes.filter(box => run.slice(1).some((point, i) => isCut(box, run[i], point)));
const lengthOf = (run: readonly Point[]) => run.slice(1).reduce((sum, [x, y], i) => sum + Math.hypot(x - run[i][0], y - run[i][1]), run.length * CORNER);

/** An arrow that leaves and arrives on one side, its long stretch moved out past what it would run through. */
function detour(arrow: ArrowElement, boxes: readonly Box[]): ArrowElement {
  let line = arrow;
  for (let i = 0; i < 8; i++) {
    const run = globalPoints(line);
    if (run.length !== 4) return line;
    const axis = Math.abs(run[1][0] - run[2][0]) < 0.01 ? 0 : 1;
    const way = Math.sign(run[1][axis] - run[0][axis]);
    const met = cutBy(run.slice(1, 3), boxes);
    if (!met.length || !way) return line;
    const edges = met.map(box => (axis ? [box.y, box.y + box.height] : [box.x, box.x + box.width])[way > 0 ? 1 : 0]);
    const at = (way > 0 ? Math.max(...edges) : Math.min(...edges)) + way * CLEAR;
    line = stretched(line, 2, [at, at]);
  }
  return line;
}

/**
 * A new arrow between two ends. Where it would run through something, a right-angled one takes other sides or a way
 * around, as far as its ends leave that open; with `isSquare` left out, a straight one then becomes right-angled.
 */
export function connected(elements: readonly DrawingElement[], from: NewEnd, to: NewEnd, style: Style, isSquare?: boolean): ArrowElement {
  const byId: ById = new Map([from, to].flatMap(end => ('on' in end ? [[end.on.id, end.on] as const] : [])));
  const make = (start: NewEnd, end: NewEnd, elbowed: boolean) => {
    const { points, ...bindings } = joined(start, end, elbowed);
    return attached({ ...(newLinear('arrow', points, { ...style, elbowed }) as ArrowElement), ...bindings }, byId);
  };
  const plain = make(from, to, isSquare === true);
  if (isSquare === false || 'at' in from || 'at' in to) return plain;
  const boxes = between(elements, [from.on, to.on]);
  const least = cutBy(globalPoints(plain), boxes).length;
  if (!least) return plain;
  const taken = elements.flatMap(element => (element.type === 'arrow' && !element.isDeleted ? [globalPoints(element)[0], ...globalPoints(element).slice(-1)] : []));
  const costOf = (run: readonly Point[]) => lengthOf(run) + [run[0], run[run.length - 1]].filter(end => taken.some(other => distance(end, other) < CLEAR / 2)).length * TAKEN;
  const sidesOf = (end: typeof from) => (end.side ? [end.side] : ARROW_SIDES);
  let best = { arrow: plain, cuts: least, length: isSquare ? costOf(globalPoints(plain)) : Infinity };
  for (const side of sidesOf(from))
    for (const other of sidesOf(to)) {
      const direct = make({ ...from, side }, { ...to, side: other }, true);
      for (const arrow of side === other ? [direct, detour(direct, boxes)] : [direct]) {
        const run = globalPoints(arrow);
        const [cuts, length] = [cutBy(run, boxes).length, costOf(run)];
        if (cuts < best.cuts || (cuts === best.cuts && cuts < least && length < best.length)) best = { arrow, cuts, length };
      }
    }
  return best.arrow;
}
