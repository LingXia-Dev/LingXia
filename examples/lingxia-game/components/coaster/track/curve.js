// Turns the layout into a smooth closed track: uniform samples with position, tangent, rider-up and right,
// banked from the speed the train will really have there. Plain arrays, so node tools can run it too.
import { NODES, RIDE } from './layout.js';
import { deg, clamp, smootherstep } from '../core/math.js';

const G = 9.81;
const add = (a, b) => [a[0] + b[0], a[1] + b[1], a[2] + b[2]];
const sub = (a, b) => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
const mul = (a, s) => [a[0] * s, a[1] * s, a[2] * s];
const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
const len = (a) => Math.hypot(a[0], a[1], a[2]);
const norm = (a) => { const l = len(a) || 1; return [a[0] / l, a[1] / l, a[2] / l]; };

export const dirFrom = (headingDeg, pitchDeg = 0) => {
  const h = deg(headingDeg), p = deg(pitchDeg);
  return [Math.sin(h) * Math.cos(p), Math.sin(p), -Math.cos(h) * Math.cos(p)];
};

/** World up pushed square to the tangent. */
const levelUp = (t) => norm(sub([0, 1, 0], mul(t, t[1])));

// ---------------------------------------------------------------- raw polyline from the nodes

function hermite(out, p0, d0, p1, d1, tag) {
  const chord = len(sub(p1, p0));
  const angle = Math.acos(clamp(dot(d0, d1), -1, 1));
  // tangent length that makes a Hermite segment follow a circular arc
  let k = chord;
  if (angle > 0.02) {
    const radius = chord / (2 * Math.sin(angle / 2));
    k = 3 * radius * (4 / 3) * Math.tan(angle / 4);
  }
  const m0 = mul(d0, k), m1 = mul(d1, k);
  const steps = Math.max(24, Math.ceil(chord * 6));
  for (let i = 1; i <= steps; i++) {
    const u = i / steps, u2 = u * u, u3 = u2 * u;
    const h00 = 2 * u3 - 3 * u2 + 1, h10 = u3 - 2 * u2 + u, h01 = -2 * u3 + 3 * u2, h11 = u3 - u2;
    out.push({
      p: [0, 1, 2].map((a) => h00 * p0[a] + h10 * m0[a] + h01 * p1[a] + h11 * m1[a]),
      up: null,
      tag,
    });
  }
}

/** Clothoid-style vertical loop: tight at the top, wide at the bottom. */
function loopElement(out, start, dir, spec, tag) {
  const f = norm([dir[0], 0, dir[2]]);
  const right = norm(cross(f, [0, 1, 0]));
  const kb = 1 / spec.bottomRadius, kt = 1 / spec.topRadius;
  const steps = 900;
  let x = 0, y = 0;
  for (let i = 1; i <= steps; i++) {
    const th0 = ((i - 1) / steps) * Math.PI * 2, th1 = (i / steps) * Math.PI * 2;
    const mid = (th0 + th1) / 2;
    const k = (kb + kt) / 2 - ((kt - kb) / 2) * Math.cos(mid);
    const ds = (th1 - th0) / k;
    x += Math.cos(mid) * ds;
    y += Math.sin(mid) * ds;
    const side = spec.offset * smootherstep(0, 1, i / steps);
    const p = add(add(start, mul(f, x)), add([0, y, 0], mul(right, side)));
    const up = norm(add(mul(f, -Math.sin(th1)), [0, Math.cos(th1), 0]));
    out.push({ p, up, tag });
  }
}

/** Corkscrew: a full roll about the rider's heart while the heart itself spirals once. */
function corkscrewElement(out, start, dir, spec, tag) {
  const f = norm([dir[0], 0, dir[2]]);
  const right = norm(cross(f, [0, 1, 0]));
  const heart = 1.1;
  const steps = 500;
  for (let i = 1; i <= steps; i++) {
    const u = i / steps;
    const phi = Math.PI * 2 * (u - (0.5 * Math.sin(Math.PI * 2 * u)) / (Math.PI * 2));
    const s = Math.sin(phi) * spec.dir, c = Math.cos(phi);
    const up = norm(add([0, c, 0], mul(right, s)));
    const centre = add(add(start, [0, heart, 0]), add(mul(f, spec.length * u), add(mul(right, s * spec.radius), [0, (1 - c) * spec.radius, 0])));
    out.push({ p: sub(centre, mul(up, heart)), up, tag });
  }
}

function rawPolyline() {
  const out = [];
  const tags = [];
  let tag = 0;
  let cursor = NODES[0].p.slice();
  let dir = dirFrom(NODES[0].h, NODES[0].pitch);
  tags.push(NODES[0].tag);
  out.push({ p: cursor.slice(), up: null, tag: 0 });
  const nodes = [...NODES.slice(1), NODES[0]];
  for (const node of nodes) {
    if (node === NODES[0]) {
      hermite(out, cursor, dir, node.p, dirFrom(node.h, node.pitch), tag);
      break;
    }
    if (node.element) {
      const fn = node.element === 'loop' ? loopElement : corkscrewElement;
      fn(out, cursor, dir, node, tag);
      cursor = out[out.length - 1].p.slice();
      continue;
    }
    const d1 = dirFrom(node.h, node.pitch);
    hermite(out, cursor, dir, node.p, d1, tag);
    cursor = node.p.slice();
    dir = d1;
    if (node.tag) {
      tags.push(node.tag);
      tag = tags.length - 1;
    }
  }
  return { points: out, tags };
}

// ---------------------------------------------------------------- resample, smooth, frames

function resample(points, ds) {
  const acc = [0];
  for (let i = 1; i < points.length; i++) acc.push(acc[i - 1] + len(sub(points[i].p, points[i - 1].p)));
  const total = acc[acc.length - 1] + len(sub(points[0].p, points[points.length - 1].p));
  const n = Math.round(total / ds);
  const step = total / n;
  const out = new Array(n);
  let j = 0;
  for (let i = 0; i < n; i++) {
    const s = i * step;
    while (j < points.length - 1 && acc[j + 1] < s) j++;
    const a = points[j], b = points[(j + 1) % points.length];
    const segLen = (j + 1 < points.length ? acc[j + 1] : total) - acc[j] || 1;
    const t = clamp((s - acc[j]) / segLen, 0, 1);
    const p = [0, 1, 2].map((k) => a.p[k] + (b.p[k] - a.p[k]) * t);
    let up = null;
    if (a.up || b.up) {
      const ua = a.up ?? b.up, ub = b.up ?? a.up;
      up = norm([0, 1, 2].map((k) => ua[k] + (ub[k] - ua[k]) * t));
    }
    out[i] = { p, up, tag: t < 0.5 ? a.tag : b.tag };
  }
  return { points: out, step, total };
}

function gaussKernel(sigma) {
  const r = Math.max(1, Math.ceil(sigma * 2.5));
  const k = [];
  let sum = 0;
  for (let i = -r; i <= r; i++) { const w = Math.exp(-(i * i) / (2 * sigma * sigma)); k.push(w); sum += w; }
  return { r, k: k.map((w) => w / sum) };
}

function smoothCyclic(values, sigma) {
  const { r, k } = gaussKernel(sigma);
  const n = values.length;
  return values.map((_, i) => {
    let s = 0;
    for (let j = -r; j <= r; j++) s += values[(i + j + n) % n] * k[j + r];
    return s;
  });
}

export function buildTrack(ds = 0.4) {
  const raw = rawPolyline();
  let { points, step } = resample(raw.points, ds);

  // Round off the joins: a Gaussian along the line, so curvature never jumps.
  const sigma = 1.5 / step;
  const xs = smoothCyclic(points.map((q) => q.p[0]), sigma);
  const ys = smoothCyclic(points.map((q) => q.p[1]), sigma);
  const zs = smoothCyclic(points.map((q) => q.p[2]), sigma);
  points = points.map((q, i) => ({ p: [xs[i], ys[i], zs[i]], up: q.up, tag: q.tag }));
  ({ points, step } = resample(points, ds));

  const n = points.length;
  const length = n * step;
  const pos = points.map((q) => q.p);
  const tan = pos.map((_, i) => norm(sub(pos[(i + 1) % n], pos[(i - 1 + n) % n])));
  const tagIds = points.map((q) => q.tag);
  const tags = raw.tags;

  const sections = {};
  for (let i = 0; i < n; i++) {
    const name = tags[tagIds[i]];
    if (!sections[name]) sections[name] = [i * step, (i + 1) * step];
    else sections[name][1] = (i + 1) * step;
  }

  // ---- design speed from energy, drag and the powered sections
  const speed = new Float64Array(n);
  let v = RIDE.stationSpeed;
  for (let i = 0; i < n; i++) {
    const name = tags[tagIds[i]];
    if (name === 'station') v = RIDE.stationSpeed;
    else if (name === 'feed') v = RIDE.feedSpeed;
    else if (name === 'lift') v = RIDE.liftSpeed;
    else if (name === 'top') v = Math.max(2.2, v - step * 0.4);
    else if (name === 'brake') v = Math.max(RIDE.brakeSpeed, Math.sqrt(Math.max(0, v * v - 2 * 8.5 * step)));
    else if (name === 'platform') v = Math.max(RIDE.stationSpeed, v - step * 0.1);
    else {
      let slope = 0;
      for (let c = 0; c < RIDE.cars; c++) slope += tan[(i - Math.round((c * RIDE.carSpacing) / step) + n * 4) % n][1];
      slope /= RIDE.cars;
      const a = -G * slope - 0.011 * G - 0.00042 * v * v;
      v = Math.sqrt(Math.max(v * v + 2 * a * step, 0));
      if (name !== 'drop') v = Math.max(v, RIDE.minSpeed);
      else v = Math.max(v, 2.2);
    }
    speed[i] = v;
  }

  // ---- frames: analytic up on the elements, banked from felt force everywhere else
  const roll = new Float64Array(n);
  const baseUp = new Array(n);
  for (let i = 0; i < n; i++) {
    const t = tan[i];
    const analytic = points[i].up;
    if (analytic) {
      baseUp[i] = norm(sub(analytic, mul(t, dot(analytic, t))));
      continue;
    }
    baseUp[i] = levelUp(t);
    const k = mul(sub(tan[(i + 4) % n], tan[(i - 4 + n) % n]), 1 / (8 * step));
    const right = norm(cross(t, baseUp[i]));
    const felt = add(mul(k, speed[i] * speed[i]), [0, G, 0]);
    const lateral = dot(felt, right);
    const vertical = dot(felt, baseUp[i]);
    const name = tags[tagIds[i]];
    const flatOnly = name === 'station' || name === 'platform' || name === 'lift' || name === 'brake' || name === 'drop' || name === 'top';
    roll[i] = flatOnly ? 0 : clamp(Math.atan2(lateral, Math.max(vertical, 0.55 * G)) * 0.95, -1.25, 1.25);
  }
  const rolled = smoothCyclic(Array.from(roll), 3.6 / step);
  let up = baseUp.map((u, i) => {
    const right = norm(cross(tan[i], u));
    return norm(add(mul(u, Math.cos(rolled[i])), mul(right, Math.sin(rolled[i]))));
  });
  // soften the seams between analytic and banked frames
  const upSigma = 1.2 / step;
  const ux = smoothCyclic(up.map((u) => u[0]), upSigma);
  const uy = smoothCyclic(up.map((u) => u[1]), upSigma);
  const uz = smoothCyclic(up.map((u) => u[2]), upSigma);
  up = up.map((_, i) => {
    const u = [ux[i], uy[i], uz[i]];
    return norm(sub(u, mul(tan[i], dot(u, tan[i]))));
  });
  const right = up.map((u, i) => norm(cross(tan[i], u)));

  const flat = (list) => { const a = new Float32Array(n * 3); list.forEach((v3, i) => a.set(v3, i * 3)); return a; };
  const track = {
    n, step, length,
    pos: flat(pos), tan: flat(tan), up: flat(up), right: flat(right),
    speed, tagIds, tags, sections,
    wrap: (s) => ((s % length) + length) % length,
    tagAt(s) { return tags[tagIds[Math.floor(this.wrap(s) / step) % n]]; },
    /** Interpolated frame at arc length s. `out` holds plain {x,y,z} or three.js vectors. */
    frame(s, out) {
      const f = this.wrap(s) / step;
      const i = Math.floor(f) % n, j = (i + 1) % n, t = f - Math.floor(f);
      const read = (arr, v3) => {
        v3.x = arr[i * 3] + (arr[j * 3] - arr[i * 3]) * t;
        v3.y = arr[i * 3 + 1] + (arr[j * 3 + 1] - arr[i * 3 + 1]) * t;
        v3.z = arr[i * 3 + 2] + (arr[j * 3 + 2] - arr[i * 3 + 2]) * t;
      };
      read(this.pos, out.pos);
      read(this.tan, out.tan);
      read(this.up, out.up);
      read(this.right, out.right);
      return out;
    },
  };
  return track;
}
