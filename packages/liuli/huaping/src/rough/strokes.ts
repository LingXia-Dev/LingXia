// MIT License, Copyright (c) 2019 Preet Shihn; the notice is in NOTICE.md.
//
// The order in which random numbers are drawn is part of the format: another tool given the same
// seed draws the same line. Keep it when changing anything here.
import { randomStream } from './random.ts';
import type { Op, Pen, Point, RoughOptions, Segment } from './types.ts';

/** How far a corner may stray, in pixels, at roughness 1. */
const STRAY = 2;
const CURVE_STEPS = 9;

export const penFor = (options: RoughOptions, seed = options.seed): Pen => ({ ...options, seed, random: randomStream(seed) });

const between = (pen: Pen, min: number, max: number, gain = 1) => pen.roughness * gain * (pen.random() * (max - min) + min);
const stray = (pen: Pen, by: number, gain = 1) => between(pen, -by, by, gain);

const move = (x: number, y: number): Op => ({ op: 'move', data: [x, y] });

function pass(x1: number, y1: number, x2: number, y2: number, pen: Pen, isSecond: boolean): Op[] {
  const lengthSquared = (x1 - x2) ** 2 + (y1 - y2) ** 2;
  const length = Math.sqrt(lengthSquared);
  // A long line drawn as loosely as a short one looks broken.
  const gain = length < 200 ? 1 : length > 500 ? 0.4 : -0.0016668 * length + 1.233334;
  const reach = STRAY * STRAY * 100 > lengthSquared ? length / 10 : STRAY;
  const by = isSecond ? reach / 2 : reach;
  const bend = 0.2 + pen.random() * 0.2;
  const bowX = stray(pen, (STRAY * (y2 - y1)) / 200, gain);
  const bowY = stray(pen, (STRAY * (x1 - x2)) / 200, gain);
  const off = () => stray(pen, by, gain);
  const corner = () => (pen.keepCorners ? 0 : off());
  return [
    move(x1 + corner(), y1 + corner()),
    {
      op: 'curve',
      data: [
        bowX + x1 + (x2 - x1) * bend + off(),
        bowY + y1 + (y2 - y1) * bend + off(),
        bowX + x1 + 2 * (x2 - x1) * bend + off(),
        bowY + y1 + 2 * (y2 - y1) * bend + off(),
        x2 + corner(),
        y2 + corner(),
      ],
    },
  ];
}

/** A line gone over twice, unless the pen makes a single pass. */
export function lineOps(x1: number, y1: number, x2: number, y2: number, pen: Pen, isSingle = pen.singleStroke === true): Op[] {
  const first = pass(x1, y1, x2, y2, pen, false);
  return isSingle ? first : [...first, ...pass(x1, y1, x2, y2, pen, true)];
}

export function polylineOps(points: readonly Point[], isClosed: boolean, pen: Pen): Op[] {
  if (points.length < 2) return [];
  const ops: Op[] = [];
  for (let i = 0; i < points.length - 1; i++) ops.push(...lineOps(...points[i], ...points[i + 1], pen));
  if (isClosed && points.length > 2) ops.push(...lineOps(...points[points.length - 1], ...points[0], pen));
  return ops;
}

/** A smooth curve through the points between the first and the last, which only steer its ends. */
function through(points: readonly Point[], pen: Pen): Op[] {
  if (points.length === 2) return lineOps(...points[0], ...points[1], pen);
  if (points.length === 3) {
    const [, [x1, y1], [x2, y2]] = points;
    return [move(x1, y1), { op: 'curve', data: [x1, y1, x2, y2, x2, y2] }];
  }
  if (points.length < 2) return [];
  const ops: Op[] = [move(points[1][0], points[1][1])];
  for (let i = 1; i + 2 < points.length; i++) {
    const [before, from, to, after] = [points[i - 1], points[i], points[i + 1], points[i + 2]];
    ops.push({
      op: 'curve',
      data: [
        from[0] + (to[0] - before[0]) / 6,
        from[1] + (to[1] - before[1]) / 6,
        to[0] + (from[0] - after[0]) / 6,
        to[1] + (from[1] - after[1]) / 6,
        to[0],
        to[1],
      ],
    });
  }
  return ops;
}

function curvePass(points: readonly Point[], by: number, pen: Pen): Op[] {
  const off = ([x, y]: Point): Point => [x + stray(pen, by), y + stray(pen, by)];
  const strayed: Point[] = [off(points[0]), off(points[0])];
  for (let i = 1; i < points.length; i++) {
    strayed.push(off(points[i]));
    if (i === points.length - 1) strayed.push(off(points[i]));
  }
  return through(strayed, pen);
}

export function curveOps(points: readonly Point[], pen: Pen): Op[] {
  if (points.length === 0) return [];
  const ops = curvePass(points, 1 + pen.roughness * 0.2, pen);
  if (pen.singleStroke) return ops;
  return [...ops, ...curvePass(points, 1.5 * (1 + pen.roughness * 0.22), penFor(pen, (pen.seed || 1) + 1))];
}

export interface Oval {
  readonly rx: number;
  readonly ry: number;
  /** Radians between two points of the outline. */
  readonly step: number;
}

export function ovalFor(width: number, height: number, pen: Pen, fitting = 1): Oval {
  const size = Math.sqrt(Math.PI * 2 * Math.sqrt(((width / 2) ** 2 + (height / 2) ** 2) / 2));
  const steps = Math.ceil(Math.max(CURVE_STEPS, (CURVE_STEPS / Math.sqrt(200)) * size));
  const rx = Math.abs(width / 2);
  const ry = Math.abs(height / 2);
  return { step: (Math.PI * 2) / steps, rx: rx + stray(pen, rx * (1 - fitting)), ry: ry + stray(pen, ry * (1 - fitting)) };
}

function ovalPoints(x: number, y: number, oval: Oval, by: number, overlap: number, pen: Pen): { all: Point[]; core: Point[] } {
  const { rx, ry } = oval;
  const all: Point[] = [];
  const core: Point[] = [];
  if (pen.roughness === 0) {
    const step = oval.step / 4;
    const at = (angle: number): Point => [x + rx * Math.cos(angle), y + ry * Math.sin(angle)];
    all.push(at(-step));
    for (let angle = 0; angle <= Math.PI * 2; angle += step) {
      core.push(at(angle));
      all.push(at(angle));
    }
    all.push(at(0), at(step));
    return { all, core };
  }
  const start = stray(pen, 0.5) - Math.PI / 2;
  const at = (angle: number, scale: number): Point => [
    stray(pen, by) + x + scale * rx * Math.cos(angle),
    stray(pen, by) + y + scale * ry * Math.sin(angle),
  ];
  all.push(at(start - oval.step, 0.9));
  const end = Math.PI * 2 + start - 0.01;
  for (let angle = start; angle < end; angle += oval.step) {
    const point = at(angle, 1);
    core.push(point);
    all.push(point);
  }
  all.push(at(start + Math.PI * 2 + overlap * 0.5, 1), at(start + overlap, 0.98), at(start + overlap * 0.5, 0.9));
  return { all, core };
}

/** An oval's outline, and the points on it a pattern fill is cut to. */
export function ovalOps(x: number, y: number, oval: Oval, pen: Pen): { ops: Op[]; points: Point[] } {
  const overlap = oval.step * between(pen, 0.1, between(pen, 0.4, 1));
  const first = ovalPoints(x, y, oval, 1, overlap, pen);
  const ops = through(first.all, pen);
  if (!pen.singleStroke && pen.roughness !== 0) ops.push(...through(ovalPoints(x, y, oval, 1.5, 0, pen).all, pen));
  return { ops, points: first.core };
}

// Each part of a wedge has its own stream, so a wider sweep extends the shape instead of redrawing it.
const WEDGE = { stroke: 0, second: 1, edges: 2, fill: 3 };

function wedgePen(pen: Pen, part: number): Pen {
  let seed = pen.seed;
  if (seed) {
    // Neighboring seeds start almost in step, so they are mixed; an even one would lose its low bits.
    seed = Math.imul(seed ^ Math.imul(part + 1, 0x9e3779b1), 0x85ebca6b);
    seed = ((seed ^ (seed >>> 15)) >>> 1) | 1;
  }
  return penFor(pen, seed);
}

const forwardSweep = (start: number, sweep: number): [number, number] =>
  sweep < 0 ? [start + sweep, Math.min(-sweep, Math.PI * 2)] : [start, Math.min(sweep, Math.PI * 2)];

/** An arc through points a step apart that runs past the end and is cut there, so growing it moves nothing drawn. */
function arcOps(cx: number, cy: number, { rx, ry, step: ovalStep }: Oval, start: number, sweep: number, by: number, pen: Pen): { ops: Op[]; points: Point[] } {
  const step = pen.roughness === 0 ? ovalStep / 4 : ovalStep;
  let steps = Math.floor(sweep / step);
  let rest = sweep / step - steps;
  if (rest < 1e-9 && steps > 0) {
    steps -= 1;
    rest = 1;
  }
  const at = (index: number, [dx, dy]: Point = [0, 0]): Point => [
    dx + cx + rx * Math.cos(start + index * step),
    dy + cy + ry * Math.sin(start + index * step),
  ];
  const off = (): Point => [stray(pen, by), stray(pen, by)];
  const points: Point[] = [at(-1, off()), at(0, pen.keepCorners ? undefined : off())];
  for (let i = 1; i <= steps; i++) {
    const [dx, dy] = off();
    // Strays less the nearer the end is, where the arc meets its edge.
    const settled = Math.min(1, sweep / step - i);
    points.push(at(i, [dx * settled, dy * settled]));
  }
  points.push(at(steps + 1), at(steps + 2));
  const ops = through(points, pen);
  const from = points[steps + 1];
  const last = ops[ops.length - 1].data;
  const mix = (a: number, b: number) => a + (b - a) * rest;
  const cut = [0, 1].map(axis => {
    const a = mix(from[axis], last[axis]);
    const b = mix(last[axis], last[axis + 2]);
    const c = mix(last[axis + 2], last[axis + 4]);
    return [a, mix(a, b), mix(mix(a, b), mix(b, c))];
  });
  const end: Point = [cx + rx * Math.cos(start + sweep), cy + ry * Math.sin(start + sweep)];
  ops[ops.length - 1] = {
    op: 'curve',
    data: [cut[0][0], cut[1][0], cut[0][1] + end[0] - cut[0][2], cut[1][1] + end[1] - cut[1][2], end[0], end[1]],
  };
  return { ops, points: [...points.slice(1, steps + 2), end] };
}

export interface Wedge {
  readonly outline: Op[];
  /** The filled area's edge, drawn apart from the outline. */
  readonly area: () => Op[];
  /** The points a pattern fill is cut to, and the pen that draws it. */
  readonly points: Point[];
  readonly fillPen: Pen;
}

/** A slice of an oval: the arc from `start` over `sweep` radians, clockwise, and the two lines to the center. */
export function wedge(x: number, y: number, width: number, height: number, from: number, over: number, pen: Pen): Wedge {
  const [start, sweep] = forwardSweep(from, over);
  const stroke = wedgePen(pen, WEDGE.stroke);
  const oval = ovalFor(width, height, stroke);
  const { ops, points } = arcOps(x, y, oval, start, sweep, 1, stroke);
  if (!pen.singleStroke && pen.roughness !== 0) ops.push(...arcOps(x, y, oval, start, sweep, 1.5, wedgePen(pen, WEDGE.second)).ops);
  const edges = wedgePen(pen, WEDGE.edges);
  const isSingle = pen.singleStroke === true || pen.roughness === 0;
  const end = start + sweep;
  ops.push(
    ...lineOps(x, y, x + oval.rx * Math.cos(start), y + oval.ry * Math.sin(start), edges, isSingle),
    ...lineOps(x + oval.rx * Math.cos(end), y + oval.ry * Math.sin(end), x, y, edges, isSingle),
  );
  const fillPen = wedgePen(pen, WEDGE.fill);
  return {
    outline: ops,
    area: () => [...arcOps(x, y, oval, start, sweep, 1, fillPen).ops, { op: 'line', data: [x, y] }],
    points: [...points, [x, y]],
    fillPen,
  };
}

/** Quadratic segments as cubic ones. */
export function cubicSegments(path: readonly Segment[]): Segment[] {
  let [x, y] = [0, 0];
  let first: Point = [0, 0];
  return path.map((segment): Segment => {
    const [key, ...n] = segment;
    const from: Point = [x, y];
    if (key === 'Z') [x, y] = first;
    else [x, y] = [n[n.length - 2], n[n.length - 1]];
    if (key === 'M') first = [x, y];
    if (key !== 'Q') return segment;
    const [cx, cy, tx, ty] = n;
    return ['C', from[0] + (2 * (cx - from[0])) / 3, from[1] + (2 * (cy - from[1])) / 3, tx + (2 * (cx - tx)) / 3, ty + (2 * (cy - ty)) / 3, tx, ty];
  });
}

function bezierOps(from: Point, [x1, y1, x2, y2, x, y]: readonly number[], pen: Pen): Op[] {
  const ops: Op[] = [];
  const by = [STRAY, STRAY + 0.3];
  for (let i = 0; i < (pen.singleStroke ? 1 : 2); i++) {
    ops.push(i === 0 || pen.keepCorners ? move(...from) : move(from[0] + stray(pen, by[0]), from[1] + stray(pen, by[0])));
    const end: Point = pen.keepCorners ? [x, y] : [x + stray(pen, by[i]), y + stray(pen, by[i])];
    ops.push({
      op: 'curve',
      data: [x1 + stray(pen, by[i]), y1 + stray(pen, by[i]), x2 + stray(pen, by[i]), y2 + stray(pen, by[i]), ...end],
    });
  }
  return ops;
}

export function pathOps(path: readonly Segment[], pen: Pen): Op[] {
  const ops: Op[] = [];
  let first: Point = [0, 0];
  let at: Point = [0, 0];
  for (const [key, ...n] of cubicSegments(path)) {
    const to: Point = key === 'Z' ? first : [n[n.length - 2], n[n.length - 1]];
    if (key === 'M') first = to;
    else if (key === 'C') ops.push(...bezierOps(at, n, pen));
    else ops.push(...lineOps(...at, ...to, pen));
    at = to;
  }
  return ops;
}

/** A solid area's edge, straying apart from the outline over it. */
export function areaOps(polygons: readonly (readonly Point[])[], pen: Pen): Op[] {
  const ops: Op[] = [];
  for (const points of polygons) {
    if (points.length <= 2) continue;
    points.forEach(([x, y], i) => ops.push({ op: i === 0 ? 'move' : 'line', data: [x + stray(pen, STRAY), y + stray(pen, STRAY)] }));
  }
  return ops;
}
