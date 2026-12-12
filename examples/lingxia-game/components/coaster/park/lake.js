// The lake: rippled water that mirrors the track and sky, paler over the shallows with a lapping edge; swan and
// pedal boats drifting with their passengers, a fountain, and a wooden dock.
import * as THREE from 'three/webgpu';
import { seatedFigure } from '../people/body.js';
import {
  Fn, vec2, vec3, vec4, float, attribute, positionWorld, positionGeometry, cameraPosition, normalize, dot, mix,
  smoothstep, pow, max, min, reflect, reflector, screenUV, texture, sin, cos, fract, positionPrevious,
} from 'three/tsl';
import { LAKE, WATER_LEVEL, heightAt } from './map.js';
import { noiseTexture } from '../core/textures.js';
import { G, QUALITY, moving, paced } from '../core/gpu.js';
import { ellipsoid, limb, blend, surfaceNets } from '../core/sdf.js';
import { merge, rod, rounded } from '../train/shapes.js';
import { Parts } from '../core/kit.js';
import { Rng } from '../core/math.js';

export const NO_MIRROR = 1;   // layer skipped by the water's reflection

const lin = (hex) => { const c = new THREE.Color(hex); return vec3(c.r, c.g, c.b); };

function water({ scene, camera, sky }) {
  const x0 = LAKE.x - LAKE.rx * 1.2, x1 = LAKE.x + LAKE.rx * 1.2, z0 = LAKE.z - LAKE.rz * 1.2, z1 = LAKE.z + LAKE.rz * 1.2;
  const geometry = new THREE.PlaneGeometry(x1 - x0, z1 - z0, 150, 190);
  geometry.rotateX(-Math.PI / 2);
  geometry.translate((x0 + x1) / 2, WATER_LEVEL, (z0 + z1) / 2);
  const pos = geometry.attributes.position;
  const depth = new Float32Array(pos.count);
  for (let i = 0; i < pos.count; i++) depth[i] = WATER_LEVEL - heightAt(pos.getX(i), pos.getZ(i));
  geometry.setAttribute('depth', new THREE.BufferAttribute(depth, 1));

  let mirror = null;
  if (QUALITY.mirror) {
    mirror = reflector({ resolutionScale: 0.45 });
    mirror.target.rotateX(-Math.PI / 2);
    mirror.target.position.set(LAKE.x, WATER_LEVEL, LAKE.z);
    scene.add(mirror.target);
    const eye = mirror.reflector.getVirtualCamera(camera).layers;
    eye.disable(NO_MIRROR);
    eye.disable(2);                       // ties, riders, people: too small to matter in ripples
  }

  const noise = texture(noiseTexture());
  const d = attribute('depth', 'float');
  const material = new THREE.MeshBasicNodeMaterial({ transparent: true, depthWrite: true });
  const height = (uvw) => noise.sample(uvw).r.mul(0.6).add(noise.sample(uvw.mul(3.1)).g.mul(0.4));
  const slope = Fn(() => {
    const p = positionWorld.xz;
    const t = G.time;
    const e = float(0.004);
    const layer = (scale, vx, vz, amp) => {
      const q = p.div(scale).add(vec2(t.mul(vx), t.mul(vz)));
      return vec2(height(q.add(vec2(e, 0))).sub(height(q.sub(vec2(e, 0)))), height(q.add(vec2(0, e))).sub(height(q.sub(vec2(0, e))))).mul(amp);
    };
    return layer(17, 0.006, 0.004, 2.4).add(layer(6.3, -0.011, 0.008, 1.5));
  });

  material.colorNode = Fn(() => {
    const s = slope().toVar();
    const N = normalize(vec3(s.x.negate(), 1, s.y.negate())).toVar();
    const V = normalize(cameraPosition.sub(positionWorld)).toVar();
    const cosI = max(dot(N, V), 0);
    const fresnel = float(0.045).add(pow(float(1).sub(cosI), 4).mul(0.93)).toVar();
    const R = reflect(V.negate(), N).toVar();
    R.y.assign(max(R.y, 0.01));
    let reflected;
    if (mirror) {
      const uvR = vec2(float(1).sub(screenUV.x).add(s.x.mul(0.07)), screenUV.y.add(s.y.mul(0.16))).clamp(0.002, 0.998);
      reflected = mirror.sample(uvR).rgb;
    } else reflected = sky.skyColor(R);
    // body: bright turquoise over the shallows, deep blue-green in the middle
    const k = smoothstep(0.0, 2.4, d);
    const body = mix(lin(0x5fd0b8), lin(0x0d6a86), k).mul(max(G.sunDir.y, 0.25).mul(0.55).add(0.52)).toVar();
    const col = mix(body, reflected.mul(0.95), fresnel).toVar();
    // sun glitter
    const H = normalize(V.add(G.sunDir));
    const spec = pow(max(dot(N, H), 0), 700).mul(28).add(pow(max(dot(N, H), 0), 90).mul(0.35));
    col.addAssign(G.sunColor.mul(spec));
    // a thin line of foam lapping the bank
    const lap = sin(G.time.mul(1.6).add(positionWorld.x.mul(0.7)).add(positionWorld.z.mul(0.5))).mul(0.045);
    const n = noise.sample(positionWorld.xz.div(2.2).add(G.time.mul(0.02))).g;
    const foam = smoothstep(0.2, 0.06, d.add(lap)).mul(smoothstep(0.35, 0.6, n));
    col.assign(mix(col, vec3(0.9, 0.94, 0.92), foam.mul(0.8)));
    return col;
  })();
  material.opacityNode = smoothstep(-0.02, 0.28, d).mul(0.97);
  const mesh = new THREE.Mesh(geometry, material);
  mesh.name = 'water';
  mesh.layers.set(NO_MIRROR);
  scene.add(mesh);
  return mesh;
}

function swanGeometry() {
  const field = blend([
    [ellipsoid(0, 0.34, 0.15, 0.62, 0.42, 1.05), 0.05],
    [ellipsoid(0, 0.55, 0.95, 0.32, 0.3, 0.42), 0.25],          // tail
    [ellipsoid(-0.5, 0.58, 0.28, 0.2, 0.34, 0.72), 0.1],        // wings
    [ellipsoid(0.5, 0.58, 0.28, 0.2, 0.34, 0.72), 0.1],
    [limb(0, 0.45, -0.68, 0, 1.12, -1.02, 0.24, 0.14), 0.2],    // neck
    [limb(0, 1.12, -1.02, 0, 1.55, -0.9, 0.14, 0.11), 0.08],
    [limb(0, 1.55, -0.9, 0, 1.66, -1.1, 0.11, 0.12), 0.06],
    [ellipsoid(0, 1.66, -1.14, 0.13, 0.14, 0.18), 0.05],
  ]);
  // a hollow for the passengers
  const seat = (x, y, z) => {
    const q = Math.hypot(x / 0.46, (y - 0.78) / 0.42, (z - 0.2) / 0.62) - 1;
    return Math.max(field(x, y, z), -q * 0.4);
  };
  return surfaceNets(seat, [-0.85, -0.12, -1.45], [0.85, 1.9, 1.42], 0.055);
}

function boats({ scene, rng }) {
  const swan = swanGeometry();
  const beak = new THREE.ConeGeometry(0.07, 0.24, 10).rotateX(-Math.PI / 2).translate(0, 1.63, -1.38);
  const eyes = merge([new THREE.SphereGeometry(0.025, 8, 6).translate(-0.11, 1.7, -1.2), new THREE.SphereGeometry(0.025, 8, 6).translate(0.11, 1.7, -1.2)]);
  const hull = merge([
    rounded(1.35, 0.4, 2.2, 0.18, 0, 0.18, 0), rounded(1.1, 0.14, 0.4, 0.06, 0, 0.42, -0.75),
    rounded(1.0, 0.5, 0.16, 0.06, 0, 0.55, 0.62, 0.12),
  ]);
  const frame = merge([rod([-0.55, 0.35, 0.65], [-0.55, 1.65, 0.45], 0.028), rod([0.55, 0.35, 0.65], [0.55, 1.65, 0.45], 0.028)]);
  const canopy = new THREE.SphereGeometry(0.85, 20, 8, 0, Math.PI * 2, 0, 0.9).scale(1, 0.55, 1.05).translate(0, 1.36, 0.28);
  const hullColours = [0xe5383b, 0x1f7ae0, 0xffc400, 0x2bb673, 0xff5fa2];

  const list = [];
  // centre and radius of each boat's lazy circle, all well inside the shore
  const spots = [[80, -22, 6], [88, -42, 5], [76, -60, 5], [74, -10, 4], [84, -64, 3.5], [66, -62, 3], [90, -26, 3], [68, -12, 2.5]];
  spots.forEach(([x, z, r], i) => {
    const parts = new Parts();
    const isSwan = i % 2 === 0;
    if (isSwan) {
      parts.push(swan, 0xfbfaf6, { rough: 0.3 });
      parts.push(beak, 0xff8a14, { rough: 0.4 });
      parts.push(eyes, 0x16181c, { rough: 0.5 });
    } else {
      parts.push(hull, hullColours[(i >> 1) % 5], { rough: 0.32 });
      parts.push(frame, 0xfbfaf6, { rough: 0.3 });
      parts.push(canopy, hullColours[((i >> 1) + 2) % 5], { rough: 0.6 });
    }
    for (const side of [-0.24, 0.24]) {
      const matrix = new THREE.Matrix4().makeTranslation(side, isSwan ? 0.5 : 0.45, 0.24);
      for (const [geometry, colour] of seatedFigure(rng)) parts.push(geometry, colour, { rough: 0.8, matrix });
    }
    const boat = parts.mesh({ double: true });
    boat.scale.setScalar(1.05);
    scene.add(moving(boat));
    list.push({ boat, x, z, r, phase: rng.range(0, 6.3), speed: rng.range(0.03, 0.07) * (rng.chance(0.5) ? 1 : -1) });
  });
  return (dt, time) => {
    for (const b of list) {
      const a = b.phase + time * b.speed;
      b.boat.position.set(b.x + Math.cos(a) * b.r, WATER_LEVEL - 0.06 + Math.sin(time * 1.7 + b.phase) * 0.025, b.z + Math.sin(a) * b.r);
      b.boat.rotation.set(Math.sin(time * 1.3 + b.phase) * 0.018, -a + (b.speed > 0 ? Math.PI : 0), Math.sin(time * 1.1 + b.phase) * 0.02);
    }
  };
}

/** Jets as thousands of droplets on ballistic arcs, computed in the vertex shader. */
function fountain({ scene, x, z }) {
  const rng = new Rng(5);
  const count = QUALITY.name === 'high' ? 2600 : 900;
  const seed = new Float32Array(count * 4);
  for (let i = 0; i < count; i++) {
    const central = i < count * 0.4;
    seed.set([rng.next(), central ? -1 : Math.floor(rng.next() * 8), rng.range(-1, 1), rng.range(-1, 1)], i * 4);
  }
  const geometry = new THREE.IcosahedronGeometry(0.055, 0);
  geometry.setAttribute('seed', new THREE.InstancedBufferAttribute(seed, 4));
  const material = new THREE.MeshBasicNodeMaterial({ transparent: true, depthWrite: false });
  material.positionNode = Fn(() => {
    const s = attribute('seed', 'vec4');
    const central = s.y.lessThan(0);
    const ang = s.y.mul(Math.PI * 2 / 8);
    const life = fract(G.time.mul(0.55).add(s.x));
    const tt = life.mul(1.82);
    const up = central.select(float(10.4), float(5.6));
    const outward = central.select(float(0), float(1.9));
    const spread = vec2(s.z, s.w).mul(central.select(float(0.55), float(0.22))).mul(tt);
    const base = central.select(vec2(0, 0), vec2(cos(ang), sin(ang)).mul(3.6));
    const drift = central.select(vec2(0, 0), vec2(cos(ang), sin(ang)).negate().mul(outward).mul(tt));
    const h = up.mul(tt).sub(tt.mul(tt).mul(4.9 * 1.15));
    const grow = float(0.6).add(life.mul(1.1));
    const place = positionGeometry.mul(grow).add(vec3(base.x.add(drift.x).add(spread.x), max(h, 0), base.y.add(drift.y).add(spread.y)));
    positionPrevious.assign(place);
    return place;
  })();
  material.colorNode = vec3(0.92, 0.97, 1.0);
  material.opacityNode = float(0.55);
  const mesh = new THREE.InstancedMesh(geometry, material, count);
  const m = new THREE.Matrix4();
  for (let i = 0; i < count; i++) mesh.setMatrixAt(i, m);
  mesh.position.set(x, WATER_LEVEL + 0.05, z);
  mesh.frustumCulled = false;
  mesh.layers.set(NO_MIRROR);
  scene.add(mesh);

  scene.add(new Parts().push(new THREE.CylinderGeometry(0.7, 0.9, 0.7, 24), 0xe6ded0, { rough: 0.8, at: [x, WATER_LEVEL + 0.1, z] }).mesh());
}

function dock({ scene }) {
  const parts = new Parts();
  for (let x = 95; x < 108; x += 0.34) parts.push(new THREE.BoxGeometry(0.3, 0.08, 3.2), 0xb98a55, { rough: 0.85, at: [x, WATER_LEVEL + 0.5, -34] });
  for (let x = 95; x <= 108; x += 3.2) {
    for (const z of [-35.7, -32.3]) parts.push(new THREE.CylinderGeometry(0.11, 0.11, 2.4, 8), 0x7a5636, { rough: 0.9, at: [x, WATER_LEVEL - 0.2, z] });
  }
  scene.add(parts.mesh());
}

export function createLake({ scene, camera, sky, updates }) {
  const rng = new Rng(88);
  water({ scene, camera, sky });
  updates.push(paced(boats({ scene, rng }), new THREE.Vector3(LAKE.x, 0, LAKE.z), camera));
  fountain({ scene, x: 82, z: -50 });
  dock({ scene });
}
