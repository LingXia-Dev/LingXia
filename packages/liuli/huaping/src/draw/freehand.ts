// MIT License, Copyright (c) 2021 Stephen Ruiz Ltd for the stroke that thins with speed or pressure,
// Copyright (c) 2023 for the even one; the notices are in NOTICE.md.
import type { Point } from '../rough/types.ts';

const add = (a: Point, b: Point): Point => [a[0] + b[0], a[1] + b[1]];
const sub = (a: Point, b: Point): Point => [a[0] - b[0], a[1] - b[1]];
const mul = (a: Point, n: number): Point => [a[0] * n, a[1] * n];
const dot = (a: Point, b: Point) => a[0] * b[0] + a[1] * b[1];
const side = (a: Point): Point => [a[1], -a[0]];
const unit = (a: Point): Point => mul(a, 1 / Math.hypot(a[0], a[1]));
const mix = (a: Point, b: Point, t: number): Point => add(a, mul(sub(b, a), t));
const farther = (a: Point, b: Point, distance: number) => (a[0] - b[0]) ** 2 + (a[1] - b[1]) ** 2 > distance;

function turn(a: Point, angle: number): Point {
  const [sin, cos] = [Math.sin(angle), Math.cos(angle)];
  return [a[0] * cos - a[1] * sin, a[0] * sin + a[1] * cos];
}
const turnAround = (a: Point, center: Point, angle: number) => add(turn(sub(a, center), angle), center);

interface StrokePoint {
  readonly at: Point;
  readonly pressure: number;
  readonly vector: Point;
  readonly distance: number;
  readonly length: number;
}

/** What the next sample cannot change, up to the start of the moving tip. */
export interface StrokeTrail {
  line?: { next: number; points: StrokePoint[] };
  cap?: number;
  sides?: { next: number; pressure: number; before: Point; wasSharp: boolean; left: Point[]; right: Point[] };
}

/** The points a stroke is drawn around, pulled together by `streamline` without repeats. */
export function centerLine(points: readonly Point[], pressures: readonly number[] | null, size: number, streamline: number, trail?: StrokeTrail): StrokePoint[] {
  if (points.length === 0) return [];
  const follow = 0.15 + (1 - streamline) * 0.85;
  if (points.length === 2) {
    const [from, to] = points;
    points = [from, ...[1, 2, 3, 4].map(i => mix(from, to, i / 4))];
    pressures = pressures && [pressures[0]];
  } else if (points.length === 1) {
    points = [points[0], add(points[0], [1, 1])];
    pressures = pressures && [pressures[0], pressures[0]];
  }
  const pressed = (pressure: number | undefined, otherwise: number) => (pressure !== undefined && pressure >= 0 ? pressure : otherwise);
  const line: StrokePoint[] = trail?.line?.points.slice() ?? [{ at: points[0], pressure: pressed(pressures?.[0], 0.25), vector: [1, 1], distance: 0, length: 0 }];
  let last = line[line.length - 1];
  let length = last.length;
  let hasStarted = line.length > 1;
  for (let i = trail?.line?.next ?? 1; i < points.length; i++) {
    const isEnd = i === points.length - 1;
    // The last sample goes straight to the pen. It gets smoothed only when another sample comes.
    if (trail && isEnd && line.length >= 10) trail.line = { next: i, points: line.slice() };
    const at = isEnd ? points[i] : mix(last.at, points[i], follow);
    if (at[0] === last.at[0] && at[1] === last.at[1]) continue;
    const distance = Math.hypot(at[0] - last.at[0], at[1] - last.at[1]);
    length += distance;
    // The first few points tremble; the stroke starts once it has gone its own width.
    if (!isEnd && !hasStarted) {
      if (length < size) continue;
      hasStarted = true;
    }
    last = { at, pressure: pressed(pressures?.[i], 0.5), vector: unit(sub(last.at, at)), distance, length };
    line.push(last);
  }
  line[0] = { ...line[0], vector: line[1]?.vector ?? [0, 0] };
  return line;
}

const THINNING = 0.6;
const SMOOTHING = 0.5;
const PRESSURE_CHANGE = 0.275;
/** A little past half a turn, so that caps close. */
const HALF_TURN = Math.PI + 0.0001;

/** The outline of a stroke whose width follows `pressures`, or the pen's speed when there are none. */
export function variableOutline(points: readonly Point[], pressures: readonly number[] | null, size: number, streamline: number, trail?: StrokeTrail): Point[] {
  const line = centerLine(points, pressures, size, streamline, trail);
  if (line.length === 0 || size <= 0) return [];
  const radiusAt = (pressure: number) => size * Math.sin(((0.5 - THINNING * (0.5 - pressure)) * Math.PI) / 2);
  const bySpeed = (before: number, distance: number) => {
    const speed = Math.min(1, distance / size);
    return Math.min(1, before + (Math.min(1, 1 - speed) - before) * (speed * PRESSURE_CHANGE));
  };
  const total = line[line.length - 1].length;
  const spacing = (size * SMOOTHING) ** 2;
  const kept = trail?.sides;
  const left = kept?.left.slice() ?? [];
  const right = kept?.right.slice() ?? [];
  let pressure = kept?.pressure ?? line
    .slice(0, 10)
    .reduce((sum, point) => (sum + (pressures ? point.pressure : bySpeed(sum, point.distance))) / 2, line[0].pressure);
  let radius = radiusAt(line[line.length - 1].pressure);
  let firstRadius: number | undefined;
  let before = kept?.before ?? line[0].vector;
  let lastLeft = left[left.length - 1] ?? line[0].at;
  let lastRight = right[right.length - 1] ?? line[0].at;
  let wasSharp = kept?.wasSharp ?? false;
  const fixed = trail?.line?.points;
  let saveAt = fixed ? fixed.length - 1 : 0;
  // A bend needs its next direction, and the last three units can still disappear into the cap.
  while (fixed && saveAt && fixed[fixed.length - 1].length - fixed[saveAt - 1].length < 3) saveAt--;
  for (let i = kept?.next ?? 0; i < line.length; i++) {
    if (trail && i && i === saveAt) trail.sides = { next: i, pressure, before, wasSharp, left: left.slice(), right: right.slice() };
    const { at, vector, distance, length } = line[i];
    const isEnd = i === line.length - 1;
    if (!isEnd && total - length < 3) continue;
    const current = pressures ? line[i].pressure : bySpeed(pressure, distance);
    radius = radiusAt(current);
    firstRadius ??= radius;
    radius = Math.max(0.01, radius);
    const next = isEnd ? vector : line[i + 1].vector;
    const ahead = isEnd ? 1 : dot(vector, next);
    const isSharpNext = ahead < 0;
    if ((dot(vector, before) < 0 && !wasSharp) || isSharpNext) {
      const off = mul(side(before), radius);
      for (let t = 0; t <= 1; t += 1 / 13) {
        lastLeft = turnAround(sub(at, off), at, HALF_TURN * t);
        lastRight = turnAround(add(at, off), at, HALF_TURN * -t);
        left.push(lastLeft);
        right.push(lastRight);
      }
      if (isSharpNext) wasSharp = true;
      continue;
    }
    wasSharp = false;
    if (isEnd) {
      const off = mul(side(vector), radius);
      left.push(sub(at, off));
      right.push(add(at, off));
      continue;
    }
    const off = mul(side(mix(next, vector, ahead)), radius);
    const onLeft = sub(at, off);
    const onRight = add(at, off);
    if (i <= 1 || farther(lastLeft, onLeft, spacing)) left.push((lastLeft = onLeft));
    if (i <= 1 || farther(lastRight, onRight, spacing)) right.push((lastRight = onRight));
    pressure = current;
    before = vector;
  }
  const start = line[0].at;
  const end = line.length > 1 ? line[line.length - 1].at : add(start, [1, 1]);
  if (line.length === 1) {
    const from = add(start, mul(unit(side(sub(start, end))), -(firstRadius || radius)));
    const dotted: Point[] = [];
    for (let t = 1 / 13; t <= 1; t += 1 / 13) dotted.push(turnAround(from, start, HALF_TURN * 2 * t));
    return dotted;
  }
  const startCap: Point[] = [];
  for (let t = 1 / 13; t <= 1; t += 1 / 13) startCap.push(turnAround(right[0], start, HALF_TURN * t));
  const endCap: Point[] = [];
  const from = add(end, mul(side(mul(line[line.length - 1].vector, -1)), radius));
  for (let t = 1 / 29; t < 1; t += 1 / 29) endCap.push(turnAround(from, end, HALF_TURN * 3 * t));
  if (trail) trail.cap = startCap.length;
  return left.concat(endCap, right.reverse(), startCap);
}

const CORNER = (75 / 180) * Math.PI;
const SIXTEENTH = Math.PI / 16;

/** The outline of a stroke `radius` wide on each side of its line all along. */
export function evenOutline(points: readonly Point[], radius: number, streamline: number): Point[] {
  const line: Point[] = [];
  let lastInput: Point | null = null;
  for (const at of points) {
    if (lastInput && lastInput[0] === at[0] && lastInput[1] === at[1]) continue;
    lastInput = at;
    line.push(line.length === 0 || streamline <= 0 ? [at[0], at[1]] : mix(line[line.length - 1], at, 1 - streamline));
  }
  const count = line.length;
  if (count === 0) return [];
  const around = (at: Point, angle: number) => add(at, mul(turn([1, 0], angle), radius));
  if (count <= 2) {
    if (radius < 0.5) return [];
    const [from, to = from] = line;
    const outline: Point[] = [];
    const angle = count === 1 ? 0 : Math.atan2(to[1] - from[1], to[0] - from[0]) + Math.PI / 2;
    for (let a = angle; a <= Math.PI + angle; a += SIXTEENTH) outline.push(around(from, a));
    for (let a = Math.PI + angle; a <= Math.PI * 2 + angle; a += SIXTEENTH) outline.push(around(to, a));
    outline.push(outline[0]);
    return outline;
  }
  const front: Point[] = [];
  const back: Point[] = [];
  const quarter = Math.PI / 2;
  let speed = 0;
  for (let i = 1; i < count - 1; i++) {
    const [before, at, after] = [line[i - 1], line[i], line[i + 1]];
    const nextSpeed = speed + (Math.hypot(at[0] - before[0], at[1] - before[1]) - speed) * 0.2;
    const toBefore = unit(sub(before, at));
    const toAfter = unit(sub(after, at));
    const [beforeFront, beforeBack] = [turn(toBefore, quarter), turn(toBefore, -quarter)];
    const [afterBack, afterFront] = [turn(toAfter, quarter), turn(toAfter, -quarter)];
    const halfway = (a: Point, b: Point, otherwise: Point) => {
      const sum = add(a, b);
      return add(at, mul(Math.hypot(...sum) === 0 ? otherwise : unit(sum), radius));
    };
    const onFront = halfway(beforeFront, afterFront, toBefore);
    const onBack = halfway(beforeBack, afterBack, toAfter);
    const full = Math.atan2(after[1] - at[1], after[0] - at[0]) - Math.atan2(before[1] - at[1], before[0] - at[0]);
    const angle = Math.atan2(Math.sin(full), Math.cos(full));
    if (Math.abs(angle) < CORNER * (nextSpeed > 35 ? 0.5 : 1)) {
      const by = Math.abs(Math.atan2(Math.sin(Math.PI - angle), Math.cos(Math.PI - angle)));
      if (by === 0) continue;
      const fan = angle < 0 ? mul(beforeFront, radius) : mul(beforeFront, -radius);
      const sign = angle < 0 ? 1 : -1;
      const [outer, inner] = angle < 0 ? [front, back] : [back, front];
      const near = angle < 0 ? onBack : onFront;
      inner.push(add(at, mul(angle < 0 ? beforeBack : beforeFront, radius)), near);
      for (let a = 0; a <= by; a += by / 4) outer.push(add(at, turn(fan, sign * a)));
      for (let a = by; a >= 0; a -= by / 4) inner.push(add(at, turn(fan, sign * a)));
      inner.push(near, add(at, mul(angle < 0 ? afterBack : afterFront, radius)));
    } else {
      front.push(onFront);
      back.push(onBack);
    }
    speed = nextSpeed;
  }
  const first = line[0];
  const last = line[count - 1];
  const startOff = mul(turn(unit(sub(line[1], first)), -quarter), radius);
  const endOff = mul(turn(unit(sub(line[count - 2], last)), quarter), -radius);
  const startCap: Point[] = [];
  for (let a = 0; a <= Math.PI; a += SIXTEENTH) startCap.unshift(add(first, turn(startOff, -a)));
  startCap.unshift(add(first, mul(startOff, -1)));
  const endCap: Point[] = [];
  for (let a = 0; a <= Math.PI * 3; a += SIXTEENTH) endCap.push(add(last, turn(endOff, -a)));
  return [...startCap, ...front, ...endCap.reverse(), ...back.reverse(), startCap[0]];
}

/** The outline as a smooth closed path through the middles of its edges. */
export function outlinePath(outline: readonly Point[]): string {
  if (!outline.length) return '';
  const n = (value: number) => Math.round(value * 100) / 100;
  const at = ([x, y]: Point) => `${n(x)} ${n(y)}`;
  let d = `M${at(outline[0])}`;
  outline.forEach((point, i) => {
    d += `Q${at(point)} ${at(mix(point, outline[(i + 1) % outline.length], 0.5))}`;
  });
  return `${d}L${at(outline[0])}Z`;
}
