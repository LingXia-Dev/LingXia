import { type Box, boxAround, distance, middleOf, rotated } from '../geometry/box.ts';
import type { DrawingElement, Point } from '../schema/types.ts';
import { newLinear, newShape } from './create.ts';
import { type Ground, lineOf, newPath } from './path.ts';

export type Meant =
  | {
      readonly kind: 'rectangle' | 'diamond' | 'ellipse';
      /** Before it is turned. */
      readonly box: Box;
      /** In radians, about the middle. */
      readonly angle: number;
    }
  | { readonly kind: 'line' | 'arrow'; readonly points: readonly Point[] }
  | {
      readonly kind: 'polygon';
      /** Closed: the last point is the first. */
      readonly points: readonly Point[];
    };

type Run = readonly Point[];
const degree = Math.PI / 180;
const origin: Point = [0, 0];
const last = (p: Run) => p[p.length - 1];
const dot = ([x, y]: Point, [u, v]: Point) => x * u + y * v;
const delta = ([x, y]: Point, [u, v]: Point): Point => [x - u, y - v];
const cross = ([x, y]: Point, [u, v]: Point) => x * v - y * u;
const axis = (angle: number): Point => [Math.cos(angle), Math.sin(angle)];
const normal = ([x, y]: Point): Point => [-y, x];
const along = ([x, y]: Point, [u, v]: Point, t: number): Point => [x + u * t, y + v * t];

function deviation(p: Point, a: Point, b: Point) {
  const ab = delta(b, a);
  const t = dot(delta(p, a), ab) / (dot(ab, ab) || 1);
  return distance(p, along(a, ab, Math.min(1, Math.max(0, t))));
}

// Average samples close together before measuring travel, especially while the pen rests.
function trace(points: Run, center: Point, size: number): Point[] {
  const run: Point[] = [];
  let length = 0;
  for (let i = 0; i < points.length;) {
    const start = points[i];
    let sum: Point = [0, 0];
    let count = 0;
    // The first sample can be a short lead-in before the intended stroke.
    do {
      sum = along(sum, delta(points[i++], center), 1 / size);
      count++;
    } while (i < points.length && distance(points[i], start) < (i === 1 ? 0.065 : 0.033) * size);
    const p = along(origin, sum, 1 / count);
    if (run.length) {
      const a = last(run);
      const d = distance(a, p);
      length += d;
      if (length > 6 || run.length > 512) return [];
      const n = Math.ceil(d / 0.035);
      for (let j = 1; j < n; j++) run.push(along(a, delta(p, a), j / n));
    }
    run.push(p);
  }
  return run;
}

function simplified(run: Run) {
  const keep = [0, run.length - 1];
  function corner(a: number, b: number, tolerance: number) {
    let worst = tolerance, split = 0;
    for (let j = a + 1; j < b; j++) {
      const d = deviation(run[j], run[a], run[b]);
      if (d > worst) [worst, split] = [d, j];
    }
    return split;
  }
  for (let i = 1; i < keep.length;) {
    if (keep.length > 10) return [];
    const split = corner(keep[i - 1], keep[i], 0.048);
    if (split) keep.splice(i, 0, split);
    else i++;
  }
  // Revisit early splits once both neighboring corners are known.
  for (let i = 1; i < keep.length - 1;) {
    const split = corner(keep[i - 1], keep[i + 1], 0.056);
    if (split) keep[i++] = split;
    else keep.splice(i, 1);
  }
  return keep.map(i => run[i]);
}

// The principal axis gives vertical and horizontal strokes the same treatment.
function direction(points: Run): readonly [Point, Point] {
  let x = 0, y = 0, xx = 0, xy = 0, yy = 0;
  for (const [u, v] of points) {
    x += u;
    y += v;
    xx += u * u;
    xy += u * v;
    yy += v * v;
  }
  const n = points.length;
  const angle = Math.atan2(2 * (xy - x * y / n), xx - yy - (x * x - y * y) / n) / 2;
  return [[x / n, y / n], axis(angle)];
}

function line(run: Run): Point[] | null {
  const a = run[0], b = last(run);
  const ab = delta(b, a);
  const len = distance(a, b);
  if (len < 0.9) return null;
  const [center, u] = direction(run);
  let progress = 0, error = 0;
  for (const p of run) {
    const t = dot(delta(p, a), ab) / len;
    if (t < progress - 0.05) return null;
    progress = Math.max(t, progress);
    error += cross(u, delta(p, center)) ** 2;
  }
  if (error > 0.016 ** 2 * run.length) return null;
  const [x, y] = along(a, ab, 0.5);
  const snap = Math.sin(4 * degree) + 1e-12;
  if (Math.abs(u[0]) <= snap) return [[x, a[1]], [x, b[1]]];
  if (Math.abs(u[1]) <= snap) return [[a[0], y], [b[0], y]];
  return [a, b];
}

function arrow(path: Run): Run | null {
  for (const tip of [1, 2]) {
    const n = path.length - tip;
    if (n !== 3 && n !== 4) continue;
    const p = path[tip];
    if (n === 4 && distance(p, path[tip + 2]) > 0.074) continue;
    const back = delta(path[tip - 1], p);
    const length = distance(path[tip - 1], p);
    if (length < 0.2) continue;
    if (tip === 2) {
      const first = distance(path[0], path[1]);
      if (first < 0.16 || dot(delta(path[0], path[1]), back) < -0.5 * first * length) continue;
    }
    // The two barbs must point back on opposite sides of the final shaft segment.
    const a = delta(path[tip + 1], p), b = delta(last(path), p);
    const da = dot(a, back) / length, db = dot(b, back) / length;
    const ha = cross(back, a) / length, hb = cross(back, b) / length;
    if (ha * hb >= 0 || Math.min(da, db) < 0.05 || Math.max(da, db) > Math.min(0.43, length * 0.85)) continue;
    if (Math.min(Math.abs(ha), Math.abs(hb)) < 0.027 || Math.abs(ha + hb) > 0.55 * Math.abs(ha - hb)) continue;
    if (Math.abs(da - db) < 0.52 * (da + db) && Math.abs(ha - hb) < 1.7 * (da + db)) return path.slice(0, tip + 1);
  }
  return null;
}

type Shape = 'rectangle' | 'diamond' | 'ellipse';
interface Fit {
  readonly kind: Shape;
  readonly center: Point;
  readonly w: number;
  readonly h: number;
  readonly angle: number;
  readonly error: number;
  readonly worst: number;
}

// Signed distance and its derivatives in the shape's own frame.
function residual(kind: Shape, x: number, y: number, w: number, h: number) {
  const a = Math.abs(x), b = Math.abs(y);
  const sx = Math.sign(x), sy = Math.sign(y);
  if (kind === 'rectangle') return a - w > b - h ? [a - w, sx, 0, -1, 0] : [b - h, 0, sy, 0, -1];
  const u = a / w, v = b / h;
  if (kind === 'diamond') {
    const d = Math.hypot(w, h);
    return [(a * h + b * w - w * h) / d, sx * h / d, sy * w / d, -u * h / d, -v * w / d];
  }
  const d = Math.hypot(u / w, v / h) || 1;
  return [(u * u + v * v - 1) / (2 * d), x / (w * w * d), y / (h * h * d), -u * u / (w * d), -v * v / (h * d)];
}

// Five unknowns: two shifts, two changes of radius and a turn.
function solve(rows: number[][]) {
  for (let i = 0; i < 5; i++) {
    const pivot = rows[i][i];
    if (pivot < 1e-9) return null;
    for (let j = i; j <= 5; j++) rows[i][j] /= pivot;
    for (let k = 0; k < 5; k++) {
      if (k === i) continue;
      const factor = rows[k][i];
      for (let j = i; j <= 5; j++) rows[k][j] -= rows[i][j] * factor;
    }
  }
  return rows.map(row => row[5]);
}

function fitted(run: Run, kind: Shape, turn: number): Fit | null {
  const box = boxAround(run.map(p => rotated(p, origin, -turn)));
  let center = rotated(middleOf(box), origin, turn);
  let w = box.width / 2, h = box.height / 2, angle = turn;
  for (let step = 0; step <= 6; step++) {
    if (!(Math.min(w, h) > 0.048 && Math.max(w, h) < 0.95)) return null;
    // A weighted least squares step limits the pull of a missed corner.
    const rows = Array.from({ length: 5 }, () => Array<number>(6).fill(0));
    const u = axis(angle), v = normal(u);
    let error = 0, worst = 0;
    for (const p of run) {
      const q = delta(p, center);
      const x = dot(q, u), y = dot(q, v);
      const [r, dx, dy, dw, dh] = residual(kind, x, y, w, h);
      worst = Math.max(worst, Math.abs(r));
      error += r * r;
      const row = [-dx, -dy, dw, dh, dx * y - dy * x, -r];
      const weight = Math.min(1, 0.02 / Math.abs(r));
      for (let i = 0; i < 5; i++) for (let j = 0; j <= 5; j++) rows[i][j] += weight * row[i] * row[j];
    }
    if (step === 6) return { kind, center, angle, w, h, error: Math.sqrt(error / run.length), worst };
    rows[4][4] += 0.001;
    const update = solve(rows);
    if (!update) return null;
    center = along(along(center, u, update[0]), v, update[1]);
    w += update[2];
    h += update[3];
    angle += Math.max(-0.15, Math.min(0.15, update[4]));
  }
  return null;
}

function orientation(hull: Run) {
  let area = Infinity, turn = 0;
  for (let i = -45; i < 45; i += 3) {
    const box = boxAround(hull.map(p => rotated(p, origin, i * degree)));
    if (box.width * box.height < area) [area, turn] = [box.width * box.height, -i * degree];
  }
  return turn;
}

function shapeOf(run: Run, hull: Run) {
  const turn = orientation(hull);
  const [, major] = direction(run);
  const diagonal = Math.atan2(major[1], major[0]);
  const diamond = Math.abs(diagonal) < Math.PI / 4 ? diagonal : diagonal - Math.sign(diagonal) * Math.PI / 2;
  let best: Fit | null = null;
  let score = Infinity;
  for (const kind of ['rectangle', 'diamond', 'ellipse'] as const) {
    const fit = fitted(run, kind, kind === 'diamond' ? diamond : turn);
    if (!fit || Math.max(fit.w, fit.h) > 7 * Math.min(fit.w, fit.h)) continue;
    if (fit.worst > 0.06 || fit.error > (kind === 'ellipse' ? 0.014 : 0.018)) continue;
    // A square on its point fits both outlines. Prefer the more level one.
    const cost = fit.error + (kind === 'ellipse' ? 0 : 0.003 * Math.abs(Math.sin(2 * fit.angle)));
    if (cost < score) [best, score] = [fit, cost];
  }
  return best;
}

function clean(fit: Fit, size: number, place: (p: Point) => Point): Meant {
  const { kind, center, w, h } = fit;
  let { angle } = fit;
  let width = 2 * w * size, height = 2 * h * size;
  if (Math.abs(angle) > Math.PI / 4) {
    angle -= Math.sign(angle) * Math.PI / 2;
    [width, height] = [height, width];
  }
  // Allow for the small bias from measuring a curve by short chords.
  const slack = kind === 'ellipse' ? 0.02 : 1e-9;
  if (Math.abs(angle) <= (8 + slack) * degree) angle = 0;
  const ratio = Math.min(width, height) / Math.max(width, height);
  if (kind !== 'diamond' && ratio >= 0.88 - (kind === 'ellipse' ? 0.001 : 1e-12)) {
    width = height = (width + height) / 2;
    if (kind === 'ellipse') angle = 0;
  }
  const [x, y] = place(center);
  return { kind, angle, box: { x: x - width / 2, y: y - height / 2, width, height } };
}

const turnAt = (a: Point, b: Point, c: Point) => cross(delta(b, a), delta(c, a));
const next = (run: Run, i: number) => run[(i + 1) % run.length];
const previous = (run: Run, i: number) => run[(i + run.length - 1) % run.length];

function hullOf(run: Run) {
  const sorted = [...run].sort(([x, y], [u, v]) => x - u || y - v);
  function half(points: Run) {
    const edge: Point[] = [];
    for (const p of points) {
      while (edge.length > 1 && turnAt(edge[edge.length - 2], last(edge), p) <= 0) edge.pop();
      edge.push(p);
    }
    edge.pop();
    return edge;
  }
  return [...half(sorted), ...half(sorted.reverse())];
}

const area = (run: Run) => Math.abs(run.reduce((sum, p, i) => sum + cross(p, next(run, i)), 0)) / 2;

function onceAround(run: Run, hull: Run) {
  const enclosed = area(hull);
  if (enclosed < 0.06 || Math.abs(area(run) - enclosed) > enclosed * 0.25) return false;
  const perimeter = hull.reduce((sum, p, i) => sum + distance(p, next(hull, i)), 0);
  let length = 0, a = run[0];
  for (const p of run) {
    const d = distance(p, a);
    if (d < 0.062) continue;
    length += d;
    a = p;
  }
  return length + distance(a, last(run)) < perimeter * 1.045 + 0.18;
}

// Keep the corners whose removal would cost the most area.
function reduceHull(hull: Point[]) {
  let least = Infinity, remove = 0;
  for (let i = 0; i < hull.length; i++) {
    const loss = turnAt(previous(hull, i), hull[i], next(hull, i));
    if (loss < least) [least, remove] = [loss, i];
  }
  hull.splice(remove, 1);
}

function polygonFit(run: Run, corners: Run) {
  let vertices = corners;
  for (let step = 0; step <= 3; step++) {
    const groups = vertices.map((): Point[] => []);
    let error = 0, worst = 0;
    for (const p of run) {
      let edge = 0, near = Infinity;
      for (let i = 0; i < vertices.length; i++) {
        const d = deviation(p, vertices[i], next(vertices, i));
        if (d < near) [near, edge] = [d, i];
      }
      groups[edge].push(p);
      error += near * near;
      worst = Math.max(worst, near);
    }
    if (step === 3) {
      if (worst > 0.048 || error > run.length * 0.014 ** 2) return null;
      const rms = Math.sqrt(error / run.length);
      const least = (rms < 0.002 ? 0.06 : 0.16) * area(vertices);
      if (vertices.some((p, i) => Math.abs(turnAt(previous(vertices, i), p, next(vertices, i))) < least)) return null;
      return { vertices, error: rms };
    }
    const lines = groups.map((g, i): readonly [Point, Point] =>
      g.length >= 3 ? direction(g) : [vertices[i], delta(next(vertices, i), vertices[i])],
    );
    // Extending the sides recovers a corner even when the gap straddles it.
    vertices = corners.map((p, i) => {
      const [a, u] = lines[i], [b, v] = lines[(i + lines.length - 1) % lines.length];
      const det = cross(u, v);
      if (Math.abs(det) < 1e-9) return p;
      const point = along(a, u, cross(delta(b, a), v) / det);
      return distance(point, p) < 0.18 ? point : p;
    });
  }
  return null;
}

function polygonOf(run: Run, hull: Point[], fit: Fit | null) {
  let best: Run | null = null;
  // Extra corners must improve the fit enough to rule out mere wobble.
  let score = fit ? fit.error * 0.88 : Infinity;
  while (hull.length >= 3) {
    if (hull.length <= 6 && hull.length !== 4) {
      const polygon = polygonFit(run, hull);
      if (polygon && polygon.error < score && polygon.vertices.every((p, i, v) => turnAt(previous(v, i), p, next(v, i)) > 0)) {
        best = polygon.vertices;
        score = polygon.error;
      }
    }
    reduceHull(hull);
  }
  return best;
}

function crossesItself(vertices: Run) {
  return vertices.some((a, i) => {
    const b = next(vertices, i);
    return vertices.some((c, j) => {
      const d = next(vertices, j);
      return turnAt(a, b, c) * turnAt(a, b, d) < 0 && turnAt(c, d, a) * turnAt(c, d, b) < 0;
    });
  });
}

// An inward corner is absent from the hull. Look for it in stroke order.
function indented(run: Run) {
  const corners = simplified(run);
  while (corners.length >= 5) {
    const first = deviation(corners[0], last(corners), corners[1]);
    const end = deviation(last(corners), corners[corners.length - 2], corners[0]);
    if (Math.min(first, end) > 0.05) break;
    if (first < end) corners.shift();
    else corners.pop();
  }
  if (corners.length !== 5 && corners.length !== 6) return null;
  const polygon = polygonFit(run, corners);
  if (!polygon || polygon.error > 0.011 || crossesItself(polygon.vertices)) return null;
  const turns = polygon.vertices.map((p, i, v) => turnAt(previous(v, i), p, next(v, i)));
  if (Math.min(...turns) >= 0 || Math.max(...turns) <= 0) return null;
  return Math.abs(area(run) - area(polygon.vertices)) < 0.03 ? polygon.vertices : null;
}

/** What a stroke was meant to be; null when it is just ink. */
export function meantBy(points: readonly Point[]): Meant | null {
  const input = points.filter(([x, y]) => Number.isFinite(x) && Number.isFinite(y));
  if (input.length < 2) return null;
  const box = boxAround(input);
  const size = Math.max(box.width, box.height);
  if (size < 20) return null;
  const center = middleOf(box);
  const place = (p: Point) => along(center, p, size);
  const run = trace(input, center, size);
  if (run.length < 2) return null;
  if (distance(run[0], last(run)) > 0.22) {
    const path = simplified(run);
    const shaft = path.length === 2 ? line(run) : arrow(path);
    return shaft && { kind: path.length === 2 ? 'line' : 'arrow', points: shaft.map(place) };
  }
  const hull = hullOf(run);
  const around = onceAround(run, hull);
  const fit = around ? shapeOf(run, hull) : null;
  let polygon = around ? polygonOf(run, hull, fit) : null;
  if (!fit && !polygon) polygon = indented(run);
  if (polygon) {
    const corners = polygon.map(place);
    return { kind: 'polygon', points: [...corners, corners[0]] };
  }
  return fit && clean(fit, size, place);
}

/** The element for it, in the look of the next shape; an arrow holds on to what its ends stand on. */
export function elementFor(meant: Meant, ground: Ground): DrawingElement | null {
  const { style } = ground;
  switch (meant.kind) {
    case 'line':
    case 'arrow':
      return lineOf(ground, { ...newPath(meant.kind, meant.points[0], style), points: meant.points });
    case 'polygon':
      return { ...newLinear('line', meant.points, { ...style, rounded: false }), polygon: true } as DrawingElement;
    default:
      return { ...newShape(meant.kind, meant.box, style), angle: (meant.angle + 2 * Math.PI) % (2 * Math.PI) };
  }
}
