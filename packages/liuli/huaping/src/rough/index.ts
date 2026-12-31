// MIT License, Copyright (c) 2019 Preet Shihn; the notice is in NOTICE.md.
import { curveToBezier, pointsOnBezierCurves, simplify } from './curves.ts';
import { patternOps } from './fills.ts';
import { areaOps, cubicSegments, curveOps, lineOps, ovalFor, ovalOps, pathOps, penFor, polylineOps, wedge } from './strokes.ts';
import type { Op, OpSet, Pen, Point, RoughOptions, Segment } from './types.ts';

export { randomStream } from './random.ts';
export { pointsOnBezierCurves, simplify } from './curves.ts';
export type { Op, OpSet, Point, RoughFill, RoughOptions, Segment } from './types.ts';

/** How much looser a solid area's own edge is than the outline over it. */
const AREA_GAIN = 0.8;

function sets(outline: Op[], pen: Pen, area: () => Op[], polygons: () => readonly (readonly Point[])[]): OpSet[] {
  const found: OpSet[] = [];
  if (pen.fill === 'solid') found.push({ type: 'area', ops: area() });
  else if (pen.fill) found.push({ type: 'pattern', ops: patternOps(polygons(), pen) });
  if (pen.outline !== false) found.push({ type: 'outline', ops: outline });
  return found;
}

const areaPen = (pen: Pen): Pen => ({ ...pen, singleStroke: true, roughness: pen.roughness ? pen.roughness + AREA_GAIN : 0 });

/** Passes joined into one area: only the first move stays. */
const joined = (ops: Op[]) => ops.filter((op, i) => i === 0 || op.op !== 'move');

export function roughLine(x1: number, y1: number, x2: number, y2: number, options: RoughOptions): OpSet[] {
  return [{ type: 'outline', ops: lineOps(x1, y1, x2, y2, penFor(options)) }];
}

export function roughPolyline(points: readonly Point[], options: RoughOptions): OpSet[] {
  return [{ type: 'outline', ops: polylineOps(points, false, penFor(options)) }];
}

export function roughPolygon(points: readonly Point[], options: RoughOptions): OpSet[] {
  const pen = penFor(options);
  return sets(polylineOps(points, true, pen), pen, () => areaOps([points], pen), () => [points]);
}

export function roughOval(x: number, y: number, width: number, height: number, options: RoughOptions, fitting = 1): OpSet[] {
  const pen = penFor(options);
  const oval = ovalFor(width, height, pen, fitting);
  const { ops, points } = ovalOps(x, y, oval, pen);
  return sets(ops, pen, () => ovalOps(x, y, oval, pen).ops, () => [points]);
}

export function roughWedge(x: number, y: number, width: number, height: number, start: number, sweep: number, options: RoughOptions): OpSet[] {
  const pen = penFor(options);
  const { outline, area, points, fillPen } = wedge(x, y, width, height, start, sweep, pen);
  return sets(outline, fillPen, area, () => [points]);
}

/** A smooth curve through `points`, filled as a closed one. */
export function roughCurve(points: readonly Point[], options: RoughOptions): OpSet[] {
  const pen = penFor(options);
  const outline = curveOps(points, pen);
  if (points.length < 3) return sets(outline, { ...pen, fill: undefined }, () => [], () => []);
  return sets(
    outline,
    pen,
    () => joined(curveOps(points, areaPen(pen))),
    () => [pointsOnBezierCurves(curveToBezier(points as Point[]), 10, (1 + pen.roughness) / 2)],
  );
}

/** The corners and curve points of a path, thinned for a pattern fill. */
function pathPolygons(path: readonly Segment[], distance: number): Point[][] {
  const polygons: Point[][] = [];
  let points: Point[] = [];
  let curve: Point[] = [];
  let first: Point = [0, 0];
  const endCurve = () => {
    if (curve.length >= 4) points.push(...pointsOnBezierCurves(curve, 1));
    curve = [];
  };
  const endPolygon = () => {
    endCurve();
    if (points.length) polygons.push(points);
    points = [];
  };
  for (const [key, ...n] of cubicSegments(path)) {
    if (key === 'M') {
      endPolygon();
      first = [n[0], n[1]];
      points.push(first);
    } else if (key === 'L') {
      endCurve();
      points.push([n[0], n[1]]);
    } else if (key === 'C') {
      if (!curve.length) curve.push([...(points[points.length - 1] ?? first)]);
      curve.push([n[0], n[1]], [n[2], n[3]], [n[4], n[5]]);
    } else {
      endCurve();
      points.push([...first]);
    }
  }
  endPolygon();
  return polygons.map(polygon => simplify(polygon, distance)).filter(polygon => polygon.length > 0);
}

/** A closed path of one part. */
export function roughPath(path: readonly Segment[], options: RoughOptions): OpSet[] {
  const pen = penFor(options);
  return sets(
    pathOps(path, pen),
    pen,
    () => joined(pathOps(path, areaPen(pen))),
    () => pathPolygons(path, (1 + pen.roughness) / 2),
  );
}

const COMMANDS = { move: 'M', line: 'L', curve: 'C' } as const;

/** As exact as a path is drawn and written: in hundredths of a pixel. */
export const hundredth = (value: number): number => Math.round(value * 100) / 100;

/** Path data for an SVG `d`. */
export function pathData(ops: readonly Op[]): string {
  let d = '';
  for (const { op, data } of ops) {
    d += COMMANDS[op];
    for (let i = 0; i < data.length; i++) d += (i ? ' ' : '') + hundredth(data[i]);
  }
  return d;
}
