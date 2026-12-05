// Canvas paths in JS: `Path2D`, the path methods it shares with the context, the SVG path
// grammar, and the geometry `isPointInPath`/`isPointInStroke` answer from without native.

/** Path op codes, a subset of the canvas stream's; a `Path2D` records the same codes. */
export const PATH_OP = Object.freeze({
  SAVE: 0, RESTORE: 1, TRANSFORM: 2, SET_TRANSFORM: 3, BEGIN_PATH: 11, MOVE: 12, LINE: 13, QUAD: 14,
  CUBIC: 15, ARC: 16, RECT: 17, ROUND_RECT: 18, CLOSE: 19, ELLIPSE: 27, ARC_TO: 28, RESET: 50,
});
const P = PATH_OP;

// Coordinates past this are refused natively; the recorder drops such a call as it drops NaN.
export const COORD = 1e7;
const RADIUS = 1e4;
const TAU = 2 * Math.PI;
export const IDENTITY = Object.freeze([1, 0, 0, 1, 0, 0]);
export const finite = value => typeof value === 'number' && Number.isFinite(value) && Math.abs(value) <= COORD;
const all = values => { for (let i = 0; i < values.length; i++) if (!finite(values[i])) return false; return true; };

/** Errors carry the web's name and LingXia's `code`. */
export const thrown = (name, message) => {
  const error = name === 'TypeError' ? TypeError(message) : name === 'RangeError' ? RangeError(message) : Error(message);
  if (error.name !== name) error.name = name;
  error.code = 'VIEW_CANVAS';
  return error;
};

/** `m` then `n`, as `transform` composes them. */
export const times = (m, [a, b, c, d, e, f]) => [
  m[0] * a + m[2] * b, m[1] * a + m[3] * b, m[0] * c + m[2] * d, m[1] * c + m[3] * d,
  m[0] * e + m[2] * f + m[4], m[1] * e + m[3] * f + m[5],
];
const apply = (m, x, y) => [m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]];
export function invert([a, b, c, d, e, f]) {
  const det = a * d - b * c;
  if (!Number.isFinite(det) || Math.abs(det) < 1e-12) return null;
  return [d / det, -b / det, -c / det, a / det, (c * f - d * e) / det, (b * e - a * f) / det];
}

/**
 * The path methods the context and `Path2D` share, checked as the standard checks them: a
 * non-finite argument ignores the call, a negative radius throws. `emit(code, ...args)` records.
 */
export function pathMethods(emit) {
  const op = (code, ...args) => { if (all(args)) emit(code, ...args); };
  return {
    closePath() { emit(P.CLOSE); },
    moveTo(x, y) { op(P.MOVE, x, y); },
    lineTo(x, y) { op(P.LINE, x, y); },
    quadraticCurveTo(cx, cy, x, y) { op(P.QUAD, cx, cy, x, y); },
    bezierCurveTo(c1x, c1y, c2x, c2y, x, y) { op(P.CUBIC, c1x, c1y, c2x, c2y, x, y); },
    arc(x, y, radius, start, end, counterclockwise = false) {
      if (!all([x, y, radius, start, end])) return;
      if (radius < 0) throw thrown('IndexSizeError', 'arc takes a radius of 0 or more');
      emit(P.ARC, x, y, radius, start, end, counterclockwise ? 1 : 0);
    },
    ellipse(x, y, radiusX, radiusY, rotation, start, end, counterclockwise = false) {
      if (!all([x, y, radiusX, radiusY, rotation, start, end])) return;
      if (radiusX < 0 || radiusY < 0) throw thrown('IndexSizeError', 'ellipse takes radii of 0 or more');
      emit(P.ELLIPSE, x, y, radiusX, radiusY, rotation, start, end, counterclockwise ? 1 : 0);
    },
    arcTo(x1, y1, x2, y2, radius) {
      if (!all([x1, y1, x2, y2, radius])) return;
      if (radius < 0) throw thrown('IndexSizeError', 'arcTo takes a radius of 0 or more');
      emit(P.ARC_TO, x1, y1, x2, y2, radius);
    },
    rect(x, y, w, h) { op(P.RECT, x, y, w, h); },
    roundRect(x, y, w, h, radii = 0) {
      if (!all([x, y, w, h])) return;
      const list = typeof radii === 'number' ? [radii] : Array.isArray(radii) ? radii : null;
      if (!list) throw thrown('TypeError', 'roundRect takes a radius or a list of radii');
      if (!list.length || list.length > 4) throw thrown('RangeError', 'roundRect takes 1 to 4 radii');
      if (list.some(r => typeof r !== 'number')) throw thrown('TypeError', 'roundRect takes radii as numbers');
      if (list.some(r => !Number.isFinite(r))) return;
      if (list.some(r => r < 0)) throw thrown('RangeError', 'roundRect takes radii of 0 or more');
      // CSS order: all; top-left/bottom-right and top-right/bottom-left; …; each corner.
      const [a, b = a, c = a, d = b] = list;
      emit(P.ROUND_RECT, x, y, w, h, ...[a, b, c, d].map(r => Math.min(r, RADIUS)));
    },
  };
}

// ---- Path2D -------------------------------------------------------------------------------------

const records = new WeakMap();
/** A `Path2D`'s recorded ops and a version that moves with each change. */
export const pathData = path => records.get(path);

/** The standard's `Path2D`: from nothing, another path, or an SVG path string. */
export class Path2D {
  constructor(source) {
    const data = { ops: [], version: 0 };
    records.set(this, data);
    const emit = (...values) => { data.ops.push(...values); data.version++; };
    Object.assign(this, pathMethods(emit));
    if (source instanceof Path2D) data.ops.push(...records.get(source).ops);
    else if (source !== undefined) svgPath(String(source), emit);
    Object.freeze(this);
  }

  /** Appends `path`'s subpaths, placed by `transform` (a 2D matrix init) if given. */
  addPath(path, transform) {
    const other = records.get(path);
    if (!other) throw thrown('TypeError', 'addPath takes a Path2D');
    const data = records.get(this);
    const m = transform === undefined ? IDENTITY : matrixInit(transform);
    if (!m.every(Number.isFinite)) return;
    const identity = m.every((v, i) => v === IDENTITY[i]);
    // Inner transforms of `path` compose under `m`; the added ops end back in identity.
    if (!identity) data.ops.push(P.SET_TRANSFORM, ...m);
    for (let i = 0; i < other.ops.length; i += opLength(other.ops, i)) {
      if (other.ops[i] === P.SET_TRANSFORM && !identity) data.ops.push(P.SET_TRANSFORM, ...times(m, other.ops.slice(i + 1, i + 7)));
      else for (let j = 0; j < opLength(other.ops, i); j++) data.ops.push(other.ops[i + j]);
    }
    if (!identity || other.ops.includes(P.SET_TRANSFORM)) data.ops.push(P.SET_TRANSFORM, ...IDENTITY);
    data.version++;
  }
}

/** A `DOMMatrix2DInit`: `a`..`f` or `m11`..`m42`, the identity where left out. */
export function matrixInit(init) {
  if (init === null || typeof init !== 'object') throw thrown('TypeError', 'a matrix is an object of a..f or m11..m42');
  const pick = (short, long, fallback) => {
    const [x, y] = [init[short], init[long]];
    // SameValueZero, as the matrix dictionary checks it.
    if (x !== undefined && y !== undefined && x !== y && !(x !== x && y !== y))
      throw thrown('TypeError', `a matrix takes ${short} and ${long} equal when both are given`);
    return x ?? y ?? fallback;
  };
  return [pick('a', 'm11', 1), pick('b', 'm12', 0), pick('c', 'm21', 0), pick('d', 'm22', 1), pick('e', 'm41', 0), pick('f', 'm42', 0)];
}

// ---- SVG path data ------------------------------------------------------------------------------

/** Records SVG path data as path ops; as SVG does, it draws up to the first error. */
export function svgPath(source, emit) {
  const tokens = source.match(/[MmLlHhVvCcSsQqTtAaZz]|[+-]?(?:\d+\.?\d*|\.\d+)(?:[eE][+-]?\d+)?|\S/g) ?? [];
  let at = 0, x = 0, y = 0, sx = 0, sy = 0, command = '', cx = null, cy = null, qx = null, qy = null;
  const number = () => {
    const token = tokens[at];
    if (token === undefined || !/^[+-]?(?:\d|\.\d)/.test(token)) throw SVG_END;
    at++;
    return Number(token);
  };
  // An arc flag may run into the next number (`a1 1 0 01 1 1`).
  const flag = () => {
    const token = tokens[at];
    if (token === '0' || token === '1') { at++; return token === '1'; }
    if (/^[01]/.test(token ?? '')) { tokens[at] = token.slice(1); return token[0] === '1'; }
    throw SVG_END;
  };
  try {
    while (at < tokens.length) {
      const token = tokens[at];
      if (/^[A-Za-z]$/.test(token)) { command = token; at++; }
      else if (!command || /[Zz]/.test(command)) break;
      else if (command === 'M') command = 'L';
      else if (command === 'm') command = 'l';
      if (!/[MmLlHhVvCcSsQqTtAaZz]/.test(command)) break;
      const rel = command === command.toLowerCase();
      const ox = rel ? x : 0, oy = rel ? y : 0;
      const upper = command.toUpperCase();
      let control = null, quadControl = null;
      switch (upper) {
        case 'M': x = ox + number(); y = oy + number(); sx = x; sy = y; emit(P.MOVE, x, y); break;
        case 'L': x = ox + number(); y = oy + number(); emit(P.LINE, x, y); break;
        case 'H': x = ox + number(); emit(P.LINE, x, y); break;
        case 'V': y = oy + number(); emit(P.LINE, x, y); break;
        case 'C': {
          const c1 = [ox + number(), oy + number()], c2 = [ox + number(), oy + number()];
          x = ox + number(); y = oy + number(); emit(P.CUBIC, ...c1, ...c2, x, y); control = c2; break;
        }
        case 'S': {
          const c1 = cx === null ? [x, y] : [2 * x - cx, 2 * y - cy];
          const c2 = [ox + number(), oy + number()];
          x = ox + number(); y = oy + number(); emit(P.CUBIC, ...c1, ...c2, x, y); control = c2; break;
        }
        case 'Q': {
          const c = [ox + number(), oy + number()];
          x = ox + number(); y = oy + number(); emit(P.QUAD, ...c, x, y); quadControl = c; break;
        }
        case 'T': {
          const c = qx === null ? [x, y] : [2 * x - qx, 2 * y - qy];
          x = ox + number(); y = oy + number(); emit(P.QUAD, ...c, x, y); quadControl = c; break;
        }
        case 'A': {
          const rx = Math.abs(number()), ry = Math.abs(number()), rotation = number();
          const large = flag(), sweep = flag();
          const [x0, y0] = [x, y];
          x = ox + number(); y = oy + number();
          svgArc(emit, x0, y0, rx, ry, rotation * Math.PI / 180, large, sweep, x, y);
          break;
        }
        case 'Z': emit(P.CLOSE); x = sx; y = sy; break;
      }
      [cx, cy] = control ?? [null, null];
      [qx, qy] = quadControl ?? [null, null];
    }
  } catch (error) {
    if (error !== SVG_END) throw error;
  }
}
const SVG_END = Symbol('svg path end');

// An SVG endpoint arc as an `ellipse` from its centre (SVG 1.1, F.6.5), radii scaled up to reach.
function svgArc(emit, x0, y0, rx, ry, phi, large, sweep, x, y) {
  if (x0 === x && y0 === y) return;
  if (!rx || !ry) { emit(P.LINE, x, y); return; }
  const [cos, sin] = [Math.cos(phi), Math.sin(phi)];
  const dx = (x0 - x) / 2, dy = (y0 - y) / 2;
  const x1 = cos * dx + sin * dy, y1 = -sin * dx + cos * dy;
  const lambda = (x1 * x1) / (rx * rx) + (y1 * y1) / (ry * ry);
  if (lambda > 1) { rx *= Math.sqrt(lambda); ry *= Math.sqrt(lambda); }
  const num = rx * rx * ry * ry - rx * rx * y1 * y1 - ry * ry * x1 * x1;
  const den = rx * rx * y1 * y1 + ry * ry * x1 * x1;
  const k = (large === sweep ? -1 : 1) * Math.sqrt(Math.max(0, num / den));
  const ccx = k * rx * y1 / ry, ccy = -k * ry * x1 / rx;
  const centerX = cos * ccx - sin * ccy + (x0 + x) / 2, centerY = sin * ccx + cos * ccy + (y0 + y) / 2;
  const angle = (ux, uy) => Math.atan2(uy, ux);
  const start = angle((x1 - ccx) / rx, (y1 - ccy) / ry);
  let delta = angle((-x1 - ccx) / rx, (-y1 - ccy) / ry) - start;
  if (sweep && delta < 0) delta += TAU;
  if (!sweep && delta > 0) delta -= TAU;
  emit(P.ELLIPSE, centerX, centerY, rx, ry, phi, start, start + delta, sweep ? 0 : 1);
}

// ---- Op lengths ---------------------------------------------------------------------------------

// Values after the code, for ops of a fixed length; the rest are worked out from their counts.
const FIXED = [0, 0, 6, 6, 1, 1, 1, 1, 1, 1, -1, 0, 2, 2, 4, 6, 6, 4, 8, 0, 1, 0, 1, 4, 4, -1, -1, 8, 5, 1, 4, -1, 1, 1, 6, 1, 1, 1, -1, -1, -1, 1, 1, 1,
  1, -1, 2, 1, 2, -1, 0, 7];
const GEOMETRY = [4, 6, 3];
/** How many values the op at `i` takes, its code included. */
export function opLength(ops, i) {
  const code = ops[i], fixed = FIXED[code];
  if (fixed >= 0) return 1 + fixed;
  switch (code) {
    case 10: return 3 + ops[i + 2]; // LINE_DASH offset n …
    case 25: return 3 + 2 * ops[i + 2]; // POINTS radius n …
    case 26: return 2 + 4 * ops[i + 1]; // RECTS n …
    case 31: { const g = GEOMETRY[ops[i + 1]]; return 3 + g + 3 * ops[i + 2 + g]; } // GRADIENT
    case 38: case 39: return ops[i + 4] ? 6 : 5; // FILL_TEXT / STROKE_TEXT
    case 40: return 3 + [2, 4, 8][ops[i + 2]]; // DRAW_IMAGE
    case 45: return 2 + ops[i + 1]; // PATH n …
    case 49: return 2 + 2 * ops[i + 1]; // LINES n …
    default: throw Error(`VIEW_CANVAS: unknown op ${code}`);
  }
}

// ---- Geometry -----------------------------------------------------------------------------------

const TOLERANCE = 0.05;
const sweepOf = (start, end, ccw) => {
  if (ccw) { const delta = start - end; return delta >= TAU ? -TAU : -(((delta % TAU) + TAU) % TAU); }
  const delta = end - start;
  return delta >= TAU ? TAU : ((delta % TAU) + TAU) % TAU;
};

/**
 * Flattened subpaths in canvas space from path ops in `ops[from, to)`, starting under `matrix`
 * with `stack` the saved matrices; other ops are skipped. Each subpath: `{ points, closed }`.
 */
export function flatten(ops, from = 0, to = ops.length, matrix = IDENTITY, stack = []) {
  const subpaths = [];
  let m = matrix, saved = [...stack], sub = null, start = null;
  const scale = m => Math.max(Math.hypot(m[0], m[1]), Math.hypot(m[2], m[3]), 1e-9);
  const begin = (x, y) => { sub = { points: [x, y], closed: false }; subpaths.push(sub); start = [x, y]; };
  const current = () => sub && [sub.points[sub.points.length - 2], sub.points[sub.points.length - 1]];
  const to2 = (x, y) => { if (!sub) begin(x, y); else sub.points.push(x, y); };
  const curve = (steps, at) => { for (let s = 1; s <= steps; s++) to2(...at(s / steps)); };
  const stepsFor = length => Math.min(256, Math.max(1, Math.ceil(Math.sqrt(length / TOLERANCE) / 2)));
  const arcPoints = (cx, cy, rx, ry, rotation, startAngle, swept) => {
    const point = t => {
      const [ux, uy] = [rx * Math.cos(t), ry * Math.sin(t)];
      return apply(m, cx + ux * Math.cos(rotation) - uy * Math.sin(rotation), cy + ux * Math.sin(rotation) + uy * Math.cos(rotation));
    };
    const first = point(startAngle);
    to2(...first);
    if (!(rx > 0 && ry > 0) || !swept) return;
    const steps = Math.min(512, Math.max(2, Math.ceil(Math.abs(swept) * Math.sqrt(Math.max(rx, ry) * scale(m) / TOLERANCE) / 4)));
    for (let s = 1; s <= steps; s++) to2(...point(startAngle + swept * s / steps));
  };
  for (let i = from; i < to; i += opLength(ops, i)) {
    const code = ops[i], a = k => ops[i + 1 + k];
    switch (code) {
      case P.SAVE: saved.push(m); break;
      case P.RESTORE: if (saved.length) m = saved.pop(); break;
      case P.TRANSFORM: m = times(m, [a(0), a(1), a(2), a(3), a(4), a(5)]); break;
      case P.SET_TRANSFORM: m = [a(0), a(1), a(2), a(3), a(4), a(5)]; break;
      case P.BEGIN_PATH: case P.RESET: subpaths.length = 0; sub = null; start = null; if (code === P.RESET) { m = IDENTITY; saved = []; } break;
      case P.MOVE: begin(...apply(m, a(0), a(1))); break;
      case P.LINE: to2(...apply(m, a(0), a(1))); break;
      case P.QUAD: {
        const c = apply(m, a(0), a(1)), p = apply(m, a(2), a(3));
        if (!sub) begin(...c);
        const p0 = current();
        curve(stepsFor(Math.hypot(c[0] - p0[0], c[1] - p0[1]) + Math.hypot(p[0] - c[0], p[1] - c[1])), t => {
          const u = 1 - t; return [u * u * p0[0] + 2 * u * t * c[0] + t * t * p[0], u * u * p0[1] + 2 * u * t * c[1] + t * t * p[1]];
        });
        break;
      }
      case P.CUBIC: {
        const c1 = apply(m, a(0), a(1)), c2 = apply(m, a(2), a(3)), p = apply(m, a(4), a(5));
        if (!sub) begin(...c1);
        const p0 = current();
        const length = Math.hypot(c1[0] - p0[0], c1[1] - p0[1]) + Math.hypot(c2[0] - c1[0], c2[1] - c1[1]) + Math.hypot(p[0] - c2[0], p[1] - c2[1]);
        curve(stepsFor(length), t => {
          const u = 1 - t;
          return [u * u * u * p0[0] + 3 * u * u * t * c1[0] + 3 * u * t * t * c2[0] + t * t * t * p[0],
            u * u * u * p0[1] + 3 * u * u * t * c1[1] + 3 * u * t * t * c2[1] + t * t * t * p[1]];
        });
        break;
      }
      case P.ARC: arcPoints(a(0), a(1), a(2), a(2), 0, a(3), sweepOf(a(3), a(4), a(5) === 1)); break;
      case P.ELLIPSE: arcPoints(a(0), a(1), a(2), a(3), a(4), a(5), sweepOf(a(5), a(6), a(7) === 1)); break;
      case P.ARC_TO: {
        const [x1, y1, x2, y2, r] = [a(0), a(1), a(2), a(3), a(4)];
        if (!sub) { begin(...apply(m, x1, y1)); break; }
        const inverse = invert(m);
        if (!inverse) break;
        const [x0, y0] = apply(inverse, ...current());
        const [ix, iy, ox, oy] = [x0 - x1, y0 - y1, x2 - x1, y2 - y1];
        const turn = ix * oy - iy * ox;
        if ((x0 === x1 && y0 === y1) || (x1 === x2 && y1 === y2) || r === 0 || Math.abs(turn) < 1e-9 * Math.hypot(ix, iy) * Math.hypot(ox, oy)) {
          to2(...apply(m, x1, y1)); break;
        }
        const [il, ol] = [Math.hypot(ix, iy), Math.hypot(ox, oy)];
        const [inx, iny, onx, ony] = [ix / il, iy / il, ox / ol, oy / ol];
        const half = Math.acos(Math.max(-1, Math.min(1, inx * onx + iny * ony))) / 2;
        const reach = r / Math.tan(half);
        const [bx, by] = [inx + onx, iny + ony], bl = Math.hypot(bx, by);
        const [ccx, ccy] = [x1 + bx / bl * (r / Math.sin(half)), y1 + by / bl * (r / Math.sin(half))];
        const startAngle = Math.atan2(y1 + iny * reach - ccy, x1 + inx * reach - ccx);
        const endAngle = Math.atan2(y1 + ony * reach - ccy, x1 + onx * reach - ccx);
        const swept = ((endAngle - startAngle + Math.PI) % TAU + TAU) % TAU - Math.PI;
        arcPoints(ccx, ccy, r, r, 0, startAngle, swept);
        break;
      }
      case P.RECT: {
        const [x, y, w, h] = [a(0), a(1), a(2), a(3)];
        begin(...apply(m, x, y)); to2(...apply(m, x + w, y)); to2(...apply(m, x + w, y + h)); to2(...apply(m, x, y + h));
        sub.closed = true;
        begin(...apply(m, x, y));
        break;
      }
      case P.ROUND_RECT: {
        const [x, y, w, h] = [a(0), a(1), a(2), a(3)];
        let r = [a(4), a(5), a(6), a(7)];
        // The standard scales all radii down together until each side fits its two corners.
        const sides = [Math.abs(w) / (r[0] + r[1]), Math.abs(h) / (r[1] + r[2]), Math.abs(w) / (r[2] + r[3]), Math.abs(h) / (r[3] + r[0])];
        const fit = Math.min(1, ...sides.filter(Number.isFinite));
        r = r.map(v => v * fit);
        const [sx, sy] = [Math.sign(w) || 1, Math.sign(h) || 1];
        // Corners clockwise from top-left, each a quarter turn of its own radius.
        const centers = [[x + sx * r[0], y + sy * r[0]], [x + w - sx * r[1], y + sy * r[1]], [x + w - sx * r[2], y + h - sy * r[2]], [x + sx * r[3], y + h - sy * r[3]]];
        const starts = [Math.PI, -Math.PI / 2, 0, Math.PI / 2];
        sub = null;
        centers.forEach(([ccx, ccy], k) => {
          if (!r[k]) { to2(...apply(m, [x, x + w, x + w, x][k], [y, y, y + h, y + h][k])); return; }
          const [rx, ry] = [sx * r[k], sy * r[k]];
          const steps = Math.max(2, Math.ceil(Math.sqrt(r[k] * scale(m) / TOLERANCE)));
          for (let s = 0; s <= steps; s++) {
            const t = starts[k] + (Math.PI / 2) * s / steps;
            to2(...apply(m, ccx + Math.abs(rx) * Math.cos(t) * sx, ccy + Math.abs(ry) * Math.sin(t) * sy));
          }
        });
        if (sub) sub.closed = true;
        begin(...apply(m, x, y));
        break;
      }
      case P.CLOSE:
        if (sub) { sub.closed = true; begin(...start); }
        break;
      default: break;
    }
  }
  return subpaths.filter(s => s.points.length >= 4 || s.closed);
}

// ---- Hit tests ----------------------------------------------------------------------------------

/** Whether `(x, y)` is inside `subpaths` under `rule`, each closed implicitly; the edge counts as in. */
export function pointInPath(subpaths, x, y, evenodd) {
  let winding = 0;
  for (const { points } of subpaths) {
    const n = points.length / 2;
    if (n < 2) continue;
    for (let i = 0; i < n; i++) {
      const [x0, y0, x1, y1] = [points[2 * i], points[2 * i + 1], points[2 * ((i + 1) % n)], points[2 * ((i + 1) % n) + 1]];
      if (segmentDistance(x, y, x0, y0, x1, y1) < 1e-9) return true;
      if (y0 <= y) { if (y1 > y && cross(x0, y0, x1, y1, x, y) > 0) winding++; }
      else if (y1 <= y && cross(x0, y0, x1, y1, x, y) < 0) winding--;
    }
  }
  return evenodd ? winding % 2 !== 0 : winding !== 0;
}
const cross = (x0, y0, x1, y1, x, y) => (x1 - x0) * (y - y0) - (x - x0) * (y1 - y0);
function segmentDistance(x, y, x0, y0, x1, y1) {
  const [dx, dy] = [x1 - x0, y1 - y0], length = dx * dx + dy * dy;
  const t = length ? Math.max(0, Math.min(1, ((x - x0) * dx + (y - y0) * dy) / length)) : 0;
  return Math.hypot(x - x0 - t * dx, y - y0 - t * dy);
}

/**
 * Whether `(x, y)` is inside the stroke of `subpaths` (canvas space) drawn with `style`
 * (`{ width, cap, join, miter, dash, dashOffset }`) under `matrix`, as the standard strokes.
 */
export function pointInStroke(subpaths, x, y, style, matrix) {
  const inverse = invert(matrix);
  if (!inverse) return false;
  const [px, py] = apply(inverse, x, y);
  const hw = style.width / 2;
  for (const sub of subpaths) {
    const points = [];
    for (let i = 0; i < sub.points.length; i += 2) {
      const [ux, uy] = apply(inverse, sub.points[i], sub.points[i + 1]);
      // Consecutive equal points add no segment.
      if (points.length && ux === points[points.length - 2] && uy === points[points.length - 1]) continue;
      points.push(ux, uy);
    }
    const closed = sub.closed && points.length >= 6;
    if (closed && points[0] === points[points.length - 2] && points[1] === points[points.length - 1]) points.length -= 2;
    const pieces = style.dash.length ? dashed(points, closed, style.dash, style.dashOffset) : [{ points, closed }];
    for (const piece of pieces) if (inPiece(piece, px, py, hw, style)) return true;
  }
  return false;
}

function inPiece({ points, closed }, px, py, hw, style) {
  const n = points.length / 2;
  if (n < 2) return false;
  const at = i => [points[2 * (i % n)], points[2 * (i % n) + 1]];
  const segments = closed ? n : n - 1;
  for (let i = 0; i < segments; i++) {
    const [x0, y0] = at(i), [x1, y1] = at(i + 1);
    const length = Math.hypot(x1 - x0, y1 - y0);
    if (!length) continue;
    const [ux, uy] = [(x1 - x0) / length, (y1 - y0) / length];
    const along = (px - x0) * ux + (py - y0) * uy, across = Math.abs((px - x0) * -uy + (py - y0) * ux);
    // Square caps reach half the width past an open end.
    const before = !closed && i === 0 && style.cap === 2 ? -hw : 0;
    const after = !closed && i === segments - 1 && style.cap === 2 ? length + hw : length;
    if (across <= hw && along >= before && along <= after) return true;
  }
  if (!closed && style.cap === 1) for (const i of [0, n - 1]) { const [cx, cy] = at(i); if (Math.hypot(px - cx, py - cy) <= hw) return true; }
  // Joins at every vertex where two segments meet.
  for (let i = closed ? 0 : 1; i < (closed ? n : n - 1); i++) {
    const [vx, vy] = at(i), [ax, ay] = at(i + n - 1), [bx, by] = at(i + 1);
    if (inJoin(px, py, vx, vy, ax, ay, bx, by, hw, style)) return true;
  }
  return false;
}

function inJoin(px, py, vx, vy, ax, ay, bx, by, hw, style) {
  if (style.join === 1) return Math.hypot(px - vx, py - vy) <= hw;
  const [l1, l2] = [Math.hypot(vx - ax, vy - ay), Math.hypot(bx - vx, by - vy)];
  if (!l1 || !l2) return false;
  const [d1x, d1y, d2x, d2y] = [(vx - ax) / l1, (vy - ay) / l1, (bx - vx) / l2, (by - vy) / l2];
  const turn = d1x * d2y - d1y * d2x;
  if (Math.abs(turn) < 1e-12) return false;
  // The outer side: the offset points of both segments at the vertex.
  const side = turn > 0 ? -1 : 1;
  const o1 = [vx + side * -d1y * hw, vy + side * d1x * hw], o2 = [vx + side * -d2y * hw, vy + side * d2x * hw];
  const polygon = [[vx, vy], o1];
  if (style.join === 0) {
    const cosTheta = -(d1x * d2x + d1y * d2y);
    const ratio = 1 / Math.sin(Math.acos(Math.max(-1, Math.min(1, cosTheta))) / 2);
    if (ratio <= style.miter) {
      const [mx, my] = [-d1y * side + -d2y * side, d1x * side + d2x * side], ml = Math.hypot(mx, my);
      polygon.push([vx + mx / ml * hw * ratio, vy + my / ml * hw * ratio]);
    }
  }
  polygon.push(o2);
  return pointInPolygon(polygon, px, py);
}

function pointInPolygon(polygon, x, y) {
  let inside = false, edge = false;
  for (let i = 0, j = polygon.length - 1; i < polygon.length; j = i++) {
    const [xi, yi] = polygon[i], [xj, yj] = polygon[j];
    if (segmentDistance(x, y, xi, yi, xj, yj) < 1e-9) edge = true;
    if ((yi > y) !== (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi) inside = !inside;
  }
  return inside || edge;
}

// The open pieces a dash pattern cuts a polyline into.
function dashed(points, closed, dash, offset) {
  const total = dash.reduce((sum, v) => sum + v, 0);
  if (!total) return [{ points, closed }];
  const pieces = [];
  let index = 0, left = 0, on = true;
  // Start `offset` into the pattern.
  let phase = ((offset % total) + total) % total;
  while (phase >= dash[index]) { phase -= dash[index]; index = (index + 1) % dash.length; on = !on; }
  left = dash[index] - phase;
  const n = points.length / 2, count = closed ? n : n - 1;
  let piece = on ? [points[0], points[1]] : null;
  for (let i = 0; i < count; i++) {
    let [x0, y0] = [points[2 * i], points[2 * i + 1]];
    const [x1, y1] = [points[2 * ((i + 1) % n)], points[2 * ((i + 1) % n) + 1]];
    let length = Math.hypot(x1 - x0, y1 - y0);
    while (length > left) {
      const t = left / length;
      const [mx, my] = [x0 + (x1 - x0) * t, y0 + (y1 - y0) * t];
      if (on) { piece.push(mx, my); pieces.push({ points: piece, closed: false }); piece = null; }
      else piece = [mx, my];
      on = !on; length -= left; [x0, y0] = [mx, my];
      index = (index + 1) % dash.length; left = dash[index];
    }
    left -= length;
    if (on) piece.push(x1, y1);
  }
  if (on && piece && piece.length >= 4) pieces.push({ points: piece, closed: false });
  return pieces;
}
