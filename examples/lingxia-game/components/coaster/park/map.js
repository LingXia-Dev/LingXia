// One map of the park: lake, paths, plazas, beds and rides. The ground paints it, everything else places from it,
// so nothing grows through a path or stands in the water.
import { clamp, smoothstep, fbm2, distToSegment } from '../core/math.js';

export const MAP = { x0: -250, z0: -270, size: 500 };   // area covered by the painted ground mask
export const WATER_LEVEL = -0.55;

export const LAKE = { x: 66, z: -37, rx: 37, rz: 49 };
export const ISLET = { x: 66.8, z: -31, r: 4.3 };

export const RIDES = {
  ferris: { x: -66, z: -186, r: 28 },
  carousel: { x: -50, z: -68, r: 10.5 },
  swings: { x: -84, z: -20, r: 11 },
  tower: { x: -108, z: -108, r: 8 },
  tent: { x: -86, z: 46, r: 15 },
  teacups: { x: -80, z: -128, r: 10 },
  gate: { x: -64, z: 162, r: 14 },
};

export const PLAZAS = [
  { x: -45, z: -18, r: 17 },
  { x: -50, z: -68, r: 17 },
  { x: -66, z: -172, r: 26 },
  { x: -48, z: 106, r: 14 },
  { x: -64, z: 152, r: 20 },
  { x: -84, z: -20, r: 15 },
  { x: -80, z: -128, r: 13 },
  { x: -108, z: -108, r: 12 },
  { x: -86, z: 46, r: 19 },
  { x: 110, z: -36, r: 9 },
  { x: 22, z: 154, r: 12 },
];

/** Paths as polylines: [width, ...points]. */
export const PATHS = [
  [9, [-64, 190], [-64, 150], [-50, 118], [-46, 80], [-45, 30], [-45, -18]],
  [8, [-45, -18], [-46, -44], [-50, -68], [-56, -100], [-64, -140], [-66, -170]],
  [6, [-45, -18], [-66, -20], [-84, -20]],
  [5, [-50, -68], [-80, -90], [-108, -108]],
  [5, [-56, -100], [-80, -128], [-108, -108]],
  [5, [-45, 30], [-66, 40], [-86, 46]],
  [5, [-84, -20], [-86, 12], [-86, 46]],
  [6, [-48, 106], [-30, 128], [-8, 152], [22, 154], [50, 153], [72, 146]],
  [4, [22, 154], [22, 146]],
  // east to the lake, north of the tunnel
  [5.5, [-46, -44], [-28, -76], [0, -90], [30, -97], [66, -99], [98, -88], [114, -62], [113, -36], [110, -10], [96, 14], [68, 28], [44, 40], [24, 66], [0, 96], [-30, 112], [-48, 106]],
  [4, [110, -36], [96, -34]],
  [4.5, [66, -99], [68, -128], [52, -142], [20, -134], [-8, -118], [-36, -136], [-66, -170]],
  [4, [98, -88], [122, -104], [122, -134], [98, -142], [68, -128]],
  [4, [-30, -18], [0, -4], [-2, 40], [-20, 66], [-45, 80]],
];

/** The round formal garden north of the lake, seen from the lift and the corkscrew. */
export const GARDEN = { x: 51, z: -116, r: 13 };

/** Flower beds: [x, z, rx, rz, rotation, colour index]. */
export const BEDS = [];
(function layBeds() {
  const ring = (cx, cz, r, n, rx, rz, c0) => {
    for (let i = 0; i < n; i++) {
      const a = (i / n) * Math.PI * 2 + 0.3;
      BEDS.push([cx + Math.cos(a) * r, cz + Math.sin(a) * r, rx, rz, a + Math.PI / 2, (c0 + i) % 5]);
    }
  };
  ring(-45, -18, 7.5, 6, 2.6, 1.1, 0);
  ring(-50, -68, 14, 10, 3, 1.0, 2);
  ring(-48, 106, 7, 5, 2.4, 1.2, 1);
  ring(-64, 152, 11, 8, 3.2, 1.4, 3);
  ring(-66, -172, 20, 9, 3.4, 1.2, 4);
  // the parterre: one round bed in the middle, eight curved ones round it in two alternating colours
  BEDS.push([GARDEN.x, GARDEN.z, 3.4, 3.4, 0, 0]);
  for (let i = 0; i < 8; i++) {
    const a = ((i + 0.5) / 8) * Math.PI * 2;
    BEDS.push([GARDEN.x + Math.cos(a) * 9, GARDEN.z + Math.sin(a) * 9, 2.9, 1.7, a + Math.PI / 2, i % 2 ? 1 : 2]);
  }
  // beds lining the promenade
  for (let z = 20; z < 100; z += 13) {
    BEDS.push([-53.6, z, 3.8, 1.1, Math.PI / 2, (z / 13) & 3]);
    BEDS.push([-36.6, z + 4, 3.8, 1.1, Math.PI / 2, ((z / 13) + 2) & 3]);
  }
  BEDS.push([0, 120, 9, 3, 0.4, 0], [-6, 106, 5, 2.4, -0.6, 2], [40, 120, 11, 3.4, 0.12, 1], [60, 62, 7, 2.6, 0.8, 4]);
})();


/** Food stands and kiosks: position, facing (radians, 0 = counter toward +Z), and what they sell. */
export const STALLS = [
  { x: -58.5, z: -6, face: 2.35, kind: 'icecream' }, { x: -59.5, z: -29, face: 0.95, kind: 'popcorn' },
  { x: -31, z: -31, face: -0.8, kind: 'lemonade' }, { x: -30, z: -5, face: -2.3, kind: 'hotdogs' },
  { x: -34.5, z: 24, face: -1.57, kind: 'churros' }, { x: -56.5, z: 56, face: 1.57, kind: 'candy' },
  { x: -34.5, z: 70, face: -1.57, kind: 'drinks' }, { x: -60.5, z: 99, face: 1.2, kind: 'icecream' },
  { x: -34, z: 109, face: -1.9, kind: 'waffles' }, { x: -32.5, z: -72, face: -1.57, kind: 'candy' },
  { x: -68, z: -56, face: 0.85, kind: 'drinks' }, { x: -43, z: -166, face: -1.9, kind: 'hotdogs' },
  { x: -91, z: -167, face: 1.9, kind: 'popcorn' }, { x: 117, z: -24, face: -1.9, kind: 'lemonade' },
  { x: 9, z: 162, face: 3.14, kind: 'souvenirs' }, { x: 35, z: 162, face: 3.14, kind: 'icecream' },
];

/** Clusters of cafe tables under striped umbrellas: x, z, radius, number of tables. */
export const TERRACES = [
  [-47, -5, 5, 4], [-56, -18, 3.5, 3], [-34, -18, 4, 3], [-55, 106, 4.5, 3], [-42, 98, 3.5, 2],
  [-62, -75, 3.5, 2], [110, -36, 6, 4], [-54, -168, 5, 3], [22, 158, 4, 3],
];

export function lakeSDF(x, z) {
  const dx = (x - LAKE.x) / LAKE.rx, dz = (z - LAKE.z) / LAKE.rz;
  const a = Math.atan2(dz, dx);
  const wobble = 1 + 0.07 * Math.sin(a * 3 + 1.1) + 0.045 * Math.sin(a * 5 + 2.4) + 0.025 * Math.sin(a * 9);
  const r = Math.hypot(dx, dz);
  return (r - wobble) * Math.min(LAKE.rx, LAKE.rz);   // roughly metres, negative inside
}

export function heightAt(x, z) {
  let h = 0;
  const lake = lakeSDF(x, z);
  if (lake < 1.2) {
    h = -3.1 * smoothstep(1.2, -6, lake);
    const islet = Math.hypot(x - ISLET.x, z - ISLET.z);
    if (islet < ISLET.r + 2.5) h = Math.max(h, 0.35 - 3.45 * smoothstep(ISLET.r - 1.2, ISLET.r + 2.5, islet));
  }
  const far = Math.hypot(x - 10, z + 20);
  if (far > 330) {
    const rise = smoothstep(330, 900, far);
    h += rise * (fbm2(x * 0.0022 + 7, z * 0.0022 - 3, 4, 5) - 0.32) * 70;
    h += smoothstep(1200, 2600, far) * fbm2(x * 0.0011, z * 0.0011, 3, 9) * 150;
  }
  return h;
}

/** Paints the ground mask: R paving, G soil of flower beds, B gravel and sand. */
export function paintMap(resolution) {
  const canvas = new OffscreenCanvas(resolution, resolution);
  const g = canvas.getContext('2d', { willReadFrequently: true });
  const k = resolution / MAP.size;
  const px = (x) => (x - MAP.x0) * k, pz = (z) => (z - MAP.z0) * k;
  g.fillStyle = '#000';
  g.fillRect(0, 0, resolution, resolution);
  g.globalCompositeOperation = 'lighter';

  const layer = (colour, draw) => {
    const c = new OffscreenCanvas(resolution, resolution);
    const x = c.getContext('2d');
    x.fillStyle = colour;
    x.strokeStyle = colour;
    x.lineCap = 'round';
    x.lineJoin = 'round';
    draw(x);
    g.drawImage(c, 0, 0);
    c.width = 0;   // LingXia port: free the layer's pixels now (a page holds 256 MiB of canvas)
  };

  layer('#f00', (x) => {
    for (const [width, ...pts] of PATHS) {
      x.lineWidth = width * k;
      x.beginPath();
      x.moveTo(px(pts[0][0]), pz(pts[0][1]));
      for (let i = 1; i < pts.length - 1; i++) {
        const mx = (pts[i][0] + pts[i + 1][0]) / 2, mz = (pts[i][1] + pts[i + 1][1]) / 2;
        x.quadraticCurveTo(px(pts[i][0]), pz(pts[i][1]), px(mx), pz(mz));
      }
      const last = pts[pts.length - 1];
      x.lineTo(px(last[0]), pz(last[1]));
      x.stroke();
    }
    for (const p of PLAZAS) {
      x.beginPath();
      x.arc(px(p.x), pz(p.z), p.r * k, 0, Math.PI * 2);
      x.fill();
    }
    // promenade round the entrance and station queue
    x.fillRect(px(2), pz(137), 52 * k, 20 * k);
    // walks of the formal garden: two rings and four spokes
    for (const [radius, width] of [[5.3, 2.2], [GARDEN.r, 2.6]]) {
      x.lineWidth = width * k;
      x.beginPath();
      x.arc(px(GARDEN.x), pz(GARDEN.z), radius * k, 0, Math.PI * 2);
      x.stroke();
    }
    x.lineWidth = 1.8 * k;
    for (let i = 0; i < 4; i++) {
      const a = (i / 4) * Math.PI * 2;
      x.beginPath();
      x.moveTo(px(GARDEN.x + Math.cos(a) * 5), pz(GARDEN.z + Math.sin(a) * 5));
      x.lineTo(px(GARDEN.x + Math.cos(a) * (GARDEN.r + 5)), pz(GARDEN.z + Math.sin(a) * (GARDEN.r + 5)));
      x.stroke();
    }
  });

  layer('#0f0', (x) => {
    for (const [bx, bz, rx, rz, rot] of BEDS) {
      x.beginPath();
      x.ellipse(px(bx), pz(bz), rx * k, rz * k, rot, 0, Math.PI * 2);
      x.fill();
    }
  });

  layer('#00f', (x) => {
    for (const r of [RIDES.carousel, RIDES.swings, RIDES.teacups, RIDES.tower]) {
      x.beginPath();
      x.arc(px(r.x), pz(r.z), (r.r + 1.5) * k, 0, Math.PI * 2);
      x.fill();
    }
    // sandy rim of the lake
    x.lineWidth = 3.4 * k;
    x.beginPath();
    for (let i = 0; i <= 160; i++) {
      const a = (i / 160) * Math.PI * 2;
      let lo = 0.5, hi = 1.8;
      for (let j = 0; j < 18; j++) {
        const m = (lo + hi) / 2;
        if (lakeSDF(LAKE.x + Math.cos(a) * LAKE.rx * m, LAKE.z + Math.sin(a) * LAKE.rz * m) < 0.6) lo = m; else hi = m;
      }
      const X = px(LAKE.x + Math.cos(a) * LAKE.rx * lo), Z = pz(LAKE.z + Math.sin(a) * LAKE.rz * lo);
      if (i) x.lineTo(X, Z); else x.moveTo(X, Z);
    }
    x.stroke();
    x.beginPath();
    x.arc(px(ISLET.x), pz(ISLET.z), (ISLET.r - 0.8) * k, 0, Math.PI * 2);
    x.lineWidth = 1.6 * k;
    x.stroke();
  });

  return canvas;
}

/** CPU queries against the painted mask plus an occupancy list. */
export function createGroundMap(canvas) {
  const res = canvas.width;
  const data = canvas.getContext('2d').getImageData(0, 0, res, res).data;
  const k = res / MAP.size;
  const sample = (x, z, ch) => {
    const u = Math.floor((x - MAP.x0) * k), v = Math.floor((z - MAP.z0) * k);
    if (u < 0 || v < 0 || u >= res || v >= res) return 0;
    return data[(v * res + u) * 4 + ch] / 255;
  };
  const blocked = [];            // circles [x, z, r]
  const cell = 12;
  const grid = new Map();
  const key = (i, j) => i * 4096 + j;
  function block(x, z, r) {
    const item = [x, z, r];
    blocked.push(item);
    for (let i = Math.floor((x - r) / cell); i <= Math.floor((x + r) / cell); i++) {
      for (let j = Math.floor((z - r) / cell); j <= Math.floor((z + r) / cell); j++) {
        const kk = key(i, j);
        if (!grid.has(kk)) grid.set(kk, []);
        grid.get(kk).push(item);
      }
    }
  }
  function occupied(x, z, r = 0) {
    for (let i = Math.floor((x - r) / cell); i <= Math.floor((x + r) / cell); i++) {
      for (let j = Math.floor((z - r) / cell); j <= Math.floor((z + r) / cell); j++) {
        const list = grid.get(key(i, j));
        if (!list) continue;
        for (const [bx, bz, br] of list) if (Math.hypot(x - bx, z - bz) < br + r) return true;
      }
    }
    return false;
  }
  const paved = (x, z) => sample(x, z, 0);
  const bed = (x, z) => sample(x, z, 1);
  const gravel = (x, z) => sample(x, z, 2);
  /** True if a thing of radius r may stand here on grass. */
  function free(x, z, r = 0.5, { allowPaving = false } = {}) {
    if (lakeSDF(x, z) < r + 1.2) return false;
    if (occupied(x, z, r)) return false;
    if (!allowPaving) {
      for (let a = 0; a < 6; a++) {
        const sx = x + Math.cos(a) * r, sz = z + Math.sin(a) * r;
        if (paved(sx, sz) > 0.3 || bed(sx, sz) > 0.3 || gravel(sx, sz) > 0.3) return false;
      }
      if (paved(x, z) > 0.3 || bed(x, z) > 0.3) return false;
    }
    return true;
  }
  return { paved, bed, gravel, block, occupied, free };
}

/** Distance from a point to the nearest path centre line, minus half its width (negative = on the path). */
export function pathDistance(x, z) {
  let best = 1e9;
  for (const [width, ...pts] of PATHS) {
    for (let i = 1; i < pts.length; i++) {
      best = Math.min(best, distToSegment(x, z, pts[i - 1][0], pts[i - 1][1], pts[i][0], pts[i][1]) - width / 2);
    }
  }
  for (const p of PLAZAS) best = Math.min(best, Math.hypot(x - p.x, z - p.z) - p.r);
  return clamp(best, -50, 1e9);
}

/** Sight lines of the film cameras, as [x, z, radius]: nothing is planted or hung in them. */
export const SIGHTLINES = [
  // the departure camera beside the feed curve
  [-24.5, 99, 6], [-20, 107, 5], [-19, 117, 6],
  [-34, 57, 4], [-27, 59, 5], [-21, 62, 5],              // crowd at the foot of the lift
  [-35.6, -69, 4], [-29.5, -63, 5], [-24, -55, 6],       // crowd under the drop
  [141, -40, 6], [139.5, -52, 5],                        // beside the airtime hills
  [48.6, -53, 4], [22.4, 55.5, 5], [24.5, 47, 4],        // lake and tunnel mouth
  [11, -75, 6], [3, -75, 5],                             // beside the loop
  [-26.5, -63, 5], [-21, -55, 5], [-19, -45, 4],         // beside the pull-out of the drop
  [-13.6, -98, 5], [-13, -89, 4], [-12, -81, 4],         // low beside the fast straight after the loop
];
