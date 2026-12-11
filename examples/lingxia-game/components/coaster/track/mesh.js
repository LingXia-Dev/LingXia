// The steel: two red running rails worn bright on top, the red spine, V ties, then the lift's chain, ratchet and
// catwalk, and the brake fins.
import * as THREE from 'three/webgpu';
import { Fn, vec3, uv, fract, smoothstep, abs, mix, float, vec2, length } from 'three/tsl';
import { mergeGeometries } from 'three/addons/utils/BufferGeometryUtils.js';
import { RIDE } from './layout.js';
import { G, QUALITY, tunnelAO } from '../core/gpu.js';

const RAIL_R = 0.078, SPINE_R = 0.21, SPINE_Y = -0.62;
const HALF = RIDE.gauge / 2;

const v = new THREE.Vector3(), a = new THREE.Vector3(), b = new THREE.Vector3(), t = new THREE.Vector3();

export function sample(track, i, out) {
  const k = ((i % track.n) + track.n) % track.n;
  out.pos.fromArray(track.pos, k * 3);
  out.tan.fromArray(track.tan, k * 3);
  out.up.fromArray(track.up, k * 3);
  out.right.fromArray(track.right, k * 3);
  return out;
}
export const makeFrame = () => ({ pos: new THREE.Vector3(), tan: new THREE.Vector3(), up: new THREE.Vector3(), right: new THREE.Vector3() });

/** A tube swept along samples [i0, i1] at (ox, oy) in the track's own frame. */
export function sweepTube(track, i0, i1, ox, oy, radius, sides, { stride = 1, colour = null, caps = false } = {}) {
  const f = makeFrame();
  const rows = [];
  for (let i = i0; i < i1; i += stride) rows.push(i);
  rows.push(i1);
  const n = rows.length, K = sides + 1;
  const pos = new Float32Array(n * K * 3), nor = new Float32Array(n * K * 3), col = new Float32Array(n * K * 3);
  const uvs = new Float32Array(n * K * 2);
  const idx = [];
  const base = new THREE.Color(1, 1, 1);
  for (let r = 0; r < n; r++) {
    sample(track, rows[r], f);
    for (let s = 0; s < K; s++) {
      const th = (s / sides) * Math.PI * 2;
      const c = Math.cos(th), sn = Math.sin(th);
      v.copy(f.right).multiplyScalar(c).addScaledVector(f.up, sn);
      const o = (r * K + s) * 3;
      v.toArray(nor, o);
      a.copy(f.pos).addScaledVector(f.right, ox).addScaledVector(f.up, oy).addScaledVector(v, radius);
      a.toArray(pos, o);
      const tint = colour ? colour(sn, c) : base;
      tint.toArray(col, o);
      uvs[(r * K + s) * 2] = rows[r] * track.step;
      uvs[(r * K + s) * 2 + 1] = s / sides;
    }
  }
  for (let r = 0; r < n - 1; r++) {
    for (let s = 0; s < sides; s++) {
      const p = r * K + s, q = p + K;
      idx.push(p, q, p + 1, p + 1, q, q + 1);
    }
  }
  const g = new THREE.BufferGeometry();
  g.setAttribute('position', new THREE.BufferAttribute(pos, 3));
  g.setAttribute('normal', new THREE.BufferAttribute(nor, 3));
  g.setAttribute('color', new THREE.BufferAttribute(col, 3));
  g.setAttribute('uv', new THREE.BufferAttribute(uvs, 2));
  g.setIndex(idx);
  return g;
}

function box(w, h, d, x = 0, y = 0, z = 0, rz = 0) {
  const g = new THREE.BoxGeometry(w, h, d);
  if (rz) g.rotateZ(rz);
  g.translate(x, y, z);
  return g;
}

/** Places instances of a geometry on the track: matrix from (right, up, back). */
function along(track, geometry, material, s0, s1, spacing, ox = 0, oy = 0, { level = false } = {}) {
  const count = Math.max(1, Math.floor((s1 - s0) / spacing));
  const mesh = new THREE.InstancedMesh(geometry, material, count);
  const f = makeFrame();
  const m = new THREE.Matrix4();
  const back = new THREE.Vector3();
  for (let i = 0; i < count; i++) {
    const s = s0 + (i + 0.5) * spacing;
    sample(track, Math.round(s / track.step), f);
    if (level) {
      back.set(-f.tan.x, 0, -f.tan.z).normalize();
      t.set(0, 1, 0);
      a.crossVectors(t, back).normalize();
      m.makeBasis(a, t, back);
    } else {
      back.copy(f.tan).negate();
      m.makeBasis(f.right, f.up, back);
    }
    b.copy(f.pos).addScaledVector(f.right, ox).addScaledVector(f.up, oy);
    m.setPosition(b);
    mesh.setMatrixAt(i, m);
  }
  mesh.computeBoundingSphere();
  return mesh;
}

export function createTrackMesh({ scene, track }) {
  const group = new THREE.Group();
  group.name = 'track';
  scene.add(group);

  const Mat = QUALITY.name === 'high' ? THREE.MeshPhysicalNodeMaterial : THREE.MeshStandardNodeMaterial;
  const redPaint = (color, extra = {}) => {
    const m = new Mat({ color, roughness: 0.34, metalness: 0.05, ...extra });
    if (m.isMeshPhysicalNodeMaterial) { m.clearcoat = 0.6; m.clearcoatRoughness = 0.18; }
    m.aoNode = tunnelAO;
    return m;
  };
  const paint = redPaint(0xd6101c);
  const railPaint = redPaint(0xffffff, { vertexColors: true });
  const steel = new THREE.MeshStandardNodeMaterial({ color: 0x565c66, roughness: 0.42, metalness: 0.75 });
  steel.aoNode = tunnelAO;
  const bright = new THREE.MeshStandardNodeMaterial({ color: 0xc9ced6, roughness: 0.3, metalness: 0.9 });
  bright.aoNode = tunnelAO;
  const deck = new THREE.MeshStandardNodeMaterial({ color: 0x9aa0a6, roughness: 0.7, metalness: 0.35 });
  const white = new THREE.MeshStandardNodeMaterial({ color: 0xf2f1ec, roughness: 0.45, metalness: 0.1 });
  const fin = new THREE.MeshStandardNodeMaterial({ color: 0xf2a21c, roughness: 0.4, metalness: 0.3 });

  const red = new THREE.Color(0xd6101c), worn = new THREE.Color(0xb7bcc6), rubbed = new THREE.Color(0xc9767a);
  const railColour = (sn) => (sn > 0.93 ? worn : sn > 0.72 ? rubbed : red);

  const chunk = Math.round(144 / track.step);
  for (let i0 = 0; i0 < track.n; i0 += chunk) {
    const i1 = Math.min(i0 + chunk, track.n);
    const merged = mergeGeometries([
      sweepTube(track, i0, i1, -HALF, 0, RAIL_R, 10, { colour: railColour }),
      sweepTube(track, i0, i1, HALF, 0, RAIL_R, 10, { colour: railColour }),
      sweepTube(track, i0, i1, 0, SPINE_Y, SPINE_R, 12, { stride: 2, colour: () => red }),
    ]);
    const mesh = new THREE.Mesh(merged, railPaint);
    mesh.castShadow = true;
    mesh.receiveShadow = true;
    group.add(mesh);
  }

  // V ties: two struts from the spine up to the rails, a thin cross bar and a saddle plate
  const strut = (side) => {
    const x0 = side * 0.1, y0 = SPINE_Y + 0.14, x1 = side * (HALF - 0.01), y1 = -0.04;
    const len = Math.hypot(x1 - x0, y1 - y0);
    return box(len, 0.075, 0.055, (x0 + x1) / 2, (y0 + y1) / 2, 0, Math.atan2(y1 - y0, x1 - x0));
  };
  const tie = mergeGeometries([
    strut(-1), strut(1),
    box(RIDE.gauge - 0.1, 0.035, 0.035, 0, -0.085, 0),
    box(0.34, 0.12, 0.09, 0, SPINE_Y + 0.17, 0),
  ]);
  // instance ties in chunks so they cull with the camera
  const tieSpacing = 0.92;
  for (let s = 0; s < track.length - 0.5; s += 184) {
    const mesh = along(track, tie, paint, s, Math.min(s + 184, track.length), tieSpacing);
    mesh.layers.set(2);
    mesh.castShadow = true;
    mesh.receiveShadow = true;
    group.add(mesh);
  }
  // flanges where the spine sections bolt together
  const flange = new THREE.CylinderGeometry(SPINE_R + 0.07, SPINE_R + 0.07, 0.09, 16);
  flange.rotateX(Math.PI / 2);
  flange.translate(0, SPINE_Y, 0);
  const flanges = along(track, flange, paint, 0, track.length, 9.2);
  flanges.layers.set(2);
  flanges.castShadow = true;
  group.add(flanges);

  // ---------------------------------------------------------------- lift hill hardware
  const liftA = track.sections.lift[0] + 1, liftB = track.sections.drop[0] + 1.2;
  const i0 = Math.round(liftA / track.step), i1 = Math.round(liftB / track.step);

  // the chain: a flat ribbon whose links scroll up the hill
  const chainGeo = (() => {
    const f = makeFrame();
    const rows = i1 - i0 + 1;
    const pos = new Float32Array(rows * 2 * 3), nor = new Float32Array(rows * 2 * 3), uvs = new Float32Array(rows * 2 * 2);
    const idx = [];
    for (let r = 0; r < rows; r++) {
      sample(track, i0 + r, f);
      for (let s = 0; s < 2; s++) {
        v.copy(f.pos).addScaledVector(f.right, (s ? 0.075 : -0.075)).addScaledVector(f.up, -0.1).toArray(pos, (r * 2 + s) * 3);
        f.up.toArray(nor, (r * 2 + s) * 3);
        uvs[(r * 2 + s) * 2] = (i0 + r) * track.step;
        uvs[(r * 2 + s) * 2 + 1] = s;
      }
      if (r < rows - 1) idx.push(r * 2, r * 2 + 1, r * 2 + 2, r * 2 + 2, r * 2 + 1, r * 2 + 3);
    }
    const g = new THREE.BufferGeometry();
    g.setAttribute('position', new THREE.BufferAttribute(pos, 3));
    g.setAttribute('normal', new THREE.BufferAttribute(nor, 3));
    g.setAttribute('uv', new THREE.BufferAttribute(uvs, 2));
    g.setIndex(idx);
    return g;
  })();
  const chainMat = new THREE.MeshStandardNodeMaterial({ roughness: 0.38, metalness: 0.85 });
  chainMat.colorNode = Fn(() => {
    const link = fract(uv().x.sub(G.time.mul(RIDE.liftSpeed)).div(0.19));
    const across = abs(uv().y.sub(0.5)).mul(2);
    const outer = smoothstep(0.95, 0.75, length(vec2(link.sub(0.5).mul(2.2), across.mul(1.05))));
    const hole = smoothstep(0.34, 0.5, length(vec2(link.sub(0.5).mul(2.4), across.mul(1.4))));
    const pin = smoothstep(0.14, 0.05, abs(link.sub(0.02)));
    return mix(vec3(0.015), vec3(0.2, 0.19, 0.18), outer.mul(hole).max(pin));
  })();
  const chain = new THREE.Mesh(chainGeo, chainMat);
  chain.receiveShadow = true;
  group.add(chain);
  // chain trough
  const trough = new THREE.Mesh(sweepTube(track, i0, i1, 0, -0.19, 0.075, 6), steel);
  trough.castShadow = true;
  group.add(trough);

  const tooth = box(0.06, 0.05, 0.13, 0, 0, 0);
  const rack = along(track, tooth, bright, liftA, liftB, 0.46, 0.23, -0.13);
  group.add(rack);
  group.add(new THREE.Mesh(sweepTube(track, i0, i1, 0.23, -0.19, 0.035, 6), steel));

  // catwalk with steps and a handrail on the left of the climb
  const stepGeo = box(0.78, 0.035, 0.27);
  const steps = along(track, stepGeo, deck, liftA + 3, track.sections.top[0] + 1, 0.42, -1.33, -0.34, { level: true });
  steps.castShadow = true;
  steps.receiveShadow = true;
  group.add(steps);
  const wa = Math.round((liftA + 3) / track.step), wb = Math.round((track.sections.top[0] + 1) / track.step);
  for (const [x, y, r, mat] of [[-0.9, -0.43, 0.045, white], [-1.76, -0.43, 0.045, white], [-1.76, 0.58, 0.03, white], [-1.76, 0.12, 0.018, white]]) {
    const m = new THREE.Mesh(sweepTube(track, wa, wb, x, y, r, 6, { stride: 3 }), mat);
    m.castShadow = true;
    group.add(m);
  }
  const post = new THREE.CylinderGeometry(0.025, 0.025, 1.04, 6);
  post.translate(0, 0.52, 0);
  const posts = along(track, post, white, liftA + 3, track.sections.top[0] + 1, 1.7, -1.76, -0.44);
  posts.castShadow = true;
  group.add(posts);
  const bracket = box(0.9, 0.05, 0.05, 0, 0, 0);
  group.add(along(track, bracket, white, liftA + 3, track.sections.top[0] + 1, 1.7, -0.9, -0.45));

  // brake fins on the brake run and through the station
  const finGeo = box(0.035, 0.17, 0.5);
  const brakes = along(track, finGeo, fin, track.sections.brake[0] + 2, track.length - 0.5, 0.62, 0, -0.09);
  brakes.castShadow = true;
  group.add(brakes);

  return { group, materials: { paint, white, steel, bright, deck } };
}
