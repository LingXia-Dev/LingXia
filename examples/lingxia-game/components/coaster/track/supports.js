// White tubular supports on concrete footers: single columns where the track is low, splayed braced pairs where it
// is high, side arms where it banks, a tower behind the drop and legs for the loop. A support never passes through
// the train's envelope: it moves, bends or is left out.
import * as THREE from 'three/webgpu';
import { makeFrame, sample } from './mesh.js';
import { WATER_LEVEL } from '../park/map.js';
import { debug } from '../core/debug.js';

export function createSupports({ scene, track, heightAt, map }) {
  const tubes = [];      // [ax, ay, az, bx, by, bz, r]
  const footers = [];    // [x, y, z, r, height]
  const collars = [];    // [point, direction, r]
  const f = makeFrame();

  // train envelope samples for clearance tests
  const env = [];
  for (let i = 0; i < track.n; i += 2) {
    sample(track, i, f);
    env.push({ s: i * track.step, p: f.pos.clone().addScaledVector(f.up, 0.75), q: f.pos.clone().addScaledVector(f.up, -0.62) });
  }
  const arcDist = (a, b) => { const d = Math.abs(a - b); return Math.min(d, track.length - d); };

  // Envelope samples bucketed in 4 m cells: a clearance test only looks at the cells around it.
  const CELL = 4;
  const cells = new Map();
  const key = (x, y, z) => `${Math.floor(x / CELL)},${Math.floor(y / CELL)},${Math.floor(z / CELL)}`;
  for (const e of env) {
    for (const k of new Set([key(e.p.x, e.p.y, e.p.z), key(e.q.x, e.q.y, e.q.z)])) {
      let list = cells.get(k);
      if (!list) cells.set(k, (list = []));
      list.push(e);
    }
  }
  const tmp = new THREE.Vector3();
  function blocked(a, b, r, s, skip = 8) {
    const len = a.distanceTo(b);
    const n = Math.max(2, Math.ceil(len / 0.7));
    for (let i = 0; i <= n; i++) {
      tmp.lerpVectors(a, b, i / n);
      const cx = Math.floor(tmp.x / CELL), cy = Math.floor(tmp.y / CELL), cz = Math.floor(tmp.z / CELL);
      for (let dx = -1; dx <= 1; dx++) for (let dy = -1; dy <= 1; dy++) for (let dz = -1; dz <= 1; dz++) {
        const list = cells.get(`${cx + dx},${cy + dy},${cz + dz}`);
        if (!list) continue;
        for (const e of list) {
          if (arcDist(e.s, s) < skip) continue;
          if (tmp.distanceToSquared(e.p) < (1.45 + r) ** 2) return true;
          if (tmp.distanceToSquared(e.q) < (0.35 + r) ** 2) return true;
        }
      }
    }
    return false;
  }

  const reserved = (x, z) => (x > 0 && x < 50 && z > 126 && z < 150) || (x > 5 && x < 34 && z > -33 && z < 42);

  const V = (x, y, z) => new THREE.Vector3(x, y, z);
  const tube = (a, b, r) => tubes.push([a.x, a.y, a.z, b.x, b.y, b.z, r]);

  function foot(x, z, r) {
    const ground = heightAt(x, z);
    const top = Math.max(ground + 0.4, WATER_LEVEL + 0.35);
    const bottom = ground - 0.4;
    footers.push([x, (top + bottom) / 2, z, r * 2.4, top - bottom]);
    map?.block(x, z, r * 3 + 0.4);
    return top - 0.05;
  }

  /** A column from `top` straight (or leaning) down to the ground at (x, z). */
  function leg(top, x, z, r, s, { check = true, skip = 8 } = {}) {
    if (reserved(x, z)) return false;
    const base = V(x, Math.max(heightAt(x, z) + 0.3, WATER_LEVEL + 0.2), z);
    if (check && blocked(base, top, r, s, skip)) return false;
    base.y = foot(x, z, r);
    tube(base, top, r);
    return true;
  }

  function column(attach, down, right, s) {
    const h = attach.y;
    const r = h < 6 ? 0.16 : h < 14 ? 0.23 : 0.28;
    if (leg(attach, attach.x, attach.z, r, s)) {
      collars.push([attach.clone(), V(0, 1, 0), r]);
      return true;
    }
    // bend round whatever is below: an arm out to the side, then straight down
    for (const off of [3.2, -3.2, 5, -5, 7, -7]) {
      const elbow = attach.clone().addScaledVector(right, off);
      elbow.y = attach.y - Math.abs(off) * 0.25;
      if (elbow.y < 1) continue;
      if (blocked(attach, elbow, r * 0.8, s)) continue;
      if (leg(elbow, elbow.x, elbow.z, r, s)) {
        tube(attach, elbow, r * 0.85);
        return true;
      }
    }
    return false;
  }

  /** Two splayed legs with cross bracing, for the high parts. */
  function pair(attach, right, s, splay = 0.13, r = 0.27) {
    const h = attach.y;
    const spread = 1.1 + h * splay;
    const sides = [-1, 1].map((side) => ({
      top: attach.clone().addScaledVector(right, side * 0.22),
      x: attach.x + right.x * side * spread,
      z: attach.z + right.z * side * spread,
    }));
    const ok = sides.map((l) => leg(l.top, l.x, l.z, r, s));
    if (!ok[0] && !ok[1]) return false;
    if (ok[0] && ok[1] && h > 9) {
      const at = (l, y) => {
        const base = V(l.x, heightAt(l.x, l.z) + 0.35, l.z);
        return base.lerp(l.top, (y - base.y) / (l.top.y - base.y));
      };
      let prev = null;
      let flip = false;
      for (let y = 4; y < h - 2; y += 7.5) {
        const a = at(sides[0], y), b = at(sides[1], y);
        if (!blocked(a, b, 0.09, s, 3)) {
          tube(a, b, 0.085);
          if (prev && !blocked(prev[flip ? 0 : 1], flip ? b : a, 0.06, s, 3)) tube(prev[flip ? 0 : 1], flip ? b : a, 0.058);
          prev = [a, b];
          flip = !flip;
        } else prev = null;
      }
    }
    return true;
  }

  const right = new THREE.Vector3(), attach = new THREE.Vector3();
  const dropStart = track.sections.drop[0], loop = track.sections.loop;
  let s = 3;
  while (s < track.length - 2) {
    const tag = track.tagAt(s);
    sample(track, Math.round(s / track.step), f);
    right.set(f.right.x, 0, f.right.z);
    if (right.lengthSq() < 0.1) right.set(-f.tan.z, 0, f.tan.x);
    right.normalize();
    attach.copy(f.pos).addScaledVector(f.up, -0.78);
    let advance = 10.5;
    const steep = Math.abs(f.tan.y) > 0.8;
    if (tag === 'tunnel' || tag === 'loop' || reserved(f.pos.x, f.pos.z)) {
      advance = 3;
    } else if (steep && tag === 'drop') {
      advance = 3;
    } else if (f.up.y > 0.62) {
      const high = attach.y > 15 || tag === 'lift' || tag === 'top';
      const ok = high ? pair(attach.clone(), right, s, tag === 'lift' || tag === 'top' ? 0.12 : 0.15, attach.y > 30 ? 0.32 : 0.25)
        : column(attach.clone(), null, right, s);
      if (!ok) advance = 3;
      else if (tag === 'lift') advance = 9.5;
      else if (attach.y < 5) advance = 8;
    } else if (f.up.y > -0.15) {
      // banked hard: reach out from the spine side, then down
      const out = V(-f.up.x, 0, -f.up.z).normalize();
      const elbow = attach.clone().addScaledVector(out, 2.2);
      elbow.y -= 0.9;
      if (elbow.y > 1 && !blocked(attach, elbow, 0.18, s) && leg(elbow, elbow.x, elbow.z, 0.24, s)) tube(attach.clone(), elbow, 0.2);
      else advance = 3;
    } else {
      advance = 3;
    }
    s += advance;
  }

  // ---- the tower behind the first drop
  {
    const west = -18.6, east = -11.4, z = -15.2;
    const topY = 58;
    for (const x of [west, east]) {
      leg(V(x + (x < -15 ? 0.9 : -0.9), topY, z), x - (x < -15 ? 4.4 : -4.4), z + 1.5, 0.36, dropStart, { check: false });
    }
    const at = (side, y) => {
      const x0 = side < 0 ? west - 4.4 : east + 4.4, x1 = side < 0 ? west + 0.9 : east - 0.9;
      const k = y / topY;
      return V(x0 + (x1 - x0) * k, y, z + 1.5 * (1 - k));
    };
    let prev = null;
    for (let y = 8; y <= topY; y += 8.3) {
      const a = at(-1, y), b = at(1, y);
      tube(a, b, 0.11);
      if (prev) { tube(prev[0], b, 0.065); tube(prev[1], a, 0.065); }
      prev = [a, b];
    }
    // struts forward to the spine of the drop
    for (const y of [20, 33.5, 46, 56]) {
      let best = 0, bd = 1e9;
      for (let ss = dropStart; ss < track.sections.drop[1]; ss += 0.4) {
        sample(track, Math.round(ss / track.step), f);
        const d = Math.abs(f.pos.y - y);
        if (d < bd) { bd = d; best = ss; }
      }
      sample(track, Math.round(best / track.step), f);
      const spine = f.pos.clone().addScaledVector(f.up, -0.8);
      tube(at(-1, spine.y), spine, 0.12);
      tube(at(1, spine.y), spine, 0.12);
    }
  }

  // ---- the loop: columns outside both vertical sides, braced to the spine at two heights
  {
    const found = [];
    for (let ss = loop[0]; ss < loop[1]; ss += 0.4) {
      sample(track, Math.round(ss / track.step), f);
      if (Math.abs(f.tan.y) > 0.985 && !found.some((q) => Math.sign(q.dir) === Math.sign(f.tan.y))) {
        found.push({ s: ss, dir: f.tan.y });
      }
    }
    for (const q of found) {
      sample(track, Math.round(q.s / track.step), f);
      const spine = f.pos.clone().addScaledVector(f.up, -0.8);
      const out = V(-f.up.x, 0, -f.up.z).normalize();
      const head = spine.clone().addScaledVector(out, 2.6);
      head.y += 1.5;
      const across = V(-out.z, 0, out.x);
      for (const side of [-1, 1]) {
        const x = head.x + across.x * side * 3.6 + out.x * 2.2, z = head.z + across.z * side * 3.6 + out.z * 2.2;
        leg(head.clone(), x, z, 0.3, q.s, { skip: 30 });
      }
      tube(head, spine, 0.18);
      const low = head.clone();
      low.y -= 7;
      const lowSpine = (() => {
        let best = null;
        for (let ss = loop[0]; ss < loop[1]; ss += 0.4) {
          sample(track, Math.round(ss / track.step), f);
          if (Math.abs(ss - q.s) < 20 && (!best || Math.abs(f.pos.y - low.y) < best.d)) {
            best = { d: Math.abs(f.pos.y - low.y), p: f.pos.clone().addScaledVector(f.up, -0.8) };
          }
        }
        return best.p;
      })();
      tube(low, lowSpine, 0.14);
    }
  }

  // ---------------------------------------------------------------- meshes
  const white = new THREE.MeshStandardNodeMaterial({ color: 0xf3f2ee, roughness: 0.42, metalness: 0.08 });
  const concrete = new THREE.MeshStandardNodeMaterial({ color: 0xc9c2b4, roughness: 0.9 });

  const cyl = new THREE.CylinderGeometry(1, 1, 1, 12, 1, true);
  const mesh = new THREE.InstancedMesh(cyl, white, tubes.length);
  const m = new THREE.Matrix4(), q = new THREE.Quaternion(), yAxis = V(0, 1, 0);
  const a = new THREE.Vector3(), b = new THREE.Vector3(), d = new THREE.Vector3(), scale = new THREE.Vector3(), mid = new THREE.Vector3();
  tubes.forEach(([ax, ay, az, bx, by, bz, r], i) => {
    a.set(ax, ay, az);
    b.set(bx, by, bz);
    d.subVectors(b, a);
    const len = d.length();
    q.setFromUnitVectors(yAxis, d.divideScalar(len || 1));
    mid.addVectors(a, b).multiplyScalar(0.5);
    m.compose(mid, q, scale.set(r, len, r));
    mesh.setMatrixAt(i, m);
  });
  mesh.castShadow = true;
  mesh.receiveShadow = true;
  mesh.name = 'supports';
  scene.add(mesh);

  // bolted joints: a ring at each end of the thick tubes
  const joints = tubes.filter((t) => t[6] >= 0.16);
  const ring = new THREE.CylinderGeometry(1, 1, 1, 12);
  const rings = new THREE.InstancedMesh(ring, white, joints.length * 2);
  joints.forEach(([ax, ay, az, bx, by, bz, r], i) => {
    a.set(ax, ay, az);
    b.set(bx, by, bz);
    d.subVectors(b, a).normalize();
    q.setFromUnitVectors(yAxis, d);
    rings.setMatrixAt(i * 2, m.compose(mid.copy(a).addScaledVector(d, 0.35), q, scale.set(r * 1.35, 0.09, r * 1.35)));
    rings.setMatrixAt(i * 2 + 1, m.compose(mid.copy(b).addScaledVector(d, -0.3), q, scale.set(r * 1.35, 0.09, r * 1.35)));
  });
  rings.castShadow = true;
  rings.layers.set(2);
  scene.add(rings);

  const block = new THREE.CylinderGeometry(0.5, 0.56, 1, 14);
  const bases = new THREE.InstancedMesh(block, concrete, footers.length);
  q.identity();
  footers.forEach(([x, y, z, w, h], i) => {
    m.compose(mid.set(x, y, z), q, scale.set(w, h, w));
    bases.setMatrixAt(i, m);
  });
  bases.castShadow = true;
  bases.receiveShadow = true;
  scene.add(bases);

  debug(`[supports] ${tubes.length} tubes, ${footers.length} footers`);
  return { tubes, footers };
}
