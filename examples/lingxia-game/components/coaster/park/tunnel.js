// The mine tunnel: a sandstone mound swept along the track, timbered portals, and inside, rings of coloured
// light that strobe past before the track throws you back out into the sun.
import * as THREE from 'three/webgpu';
import { Fn, vec2, vec3, float, texture, positionWorld, normalWorld, attribute, mix, smoothstep as step3, bumpMap } from 'three/tsl';
import { mergeGeometries } from 'three/addons/utils/BufferGeometryUtils.js';
import { Parts, strut } from '../core/kit.js';
import { tunnelAO } from '../core/gpu.js';
import { noiseTexture } from '../core/textures.js';
import { plantMaterial } from './vegetation.js';
import { bushGeometry, broadGeometry, farTreeGeometry } from './plants.js';
import { Rng, PI, valueNoise2, fbm2, smoothstep, lerp } from '../core/math.js';

const HALF_W = 3.05, SPRING = 1.15;        // inner arch: half width, height of the springline above the rail

export function createTunnel({ scene, track, camera }) {
  const [s0, s1] = track.sections.tunnel;
  const length = s1 - s0;
  const f = { pos: new THREE.Vector3(), tan: new THREE.Vector3(), up: new THREE.Vector3(), right: new THREE.Vector3() };
  const UP = new THREE.Vector3(0, 1, 0);
  const frameAt = (d) => {
    track.frame(s0 + d, f);
    const flat = new THREE.Vector3(f.tan.x, 0, f.tan.z).normalize();
    return { p: f.pos.clone(), t: flat, r: new THREE.Vector3().crossVectors(flat, UP).normalize() };
  };

  /** Inner profile at parameter u in [0,1]: left wall foot, over the arch, right wall foot. */
  const inner = (u, rail, grow = 0) => {
    const wall = rail + SPRING, r = HALF_W + grow;
    const legs = wall, arc = PI * r, total = legs * 2 + arc;
    let d = u * total;
    if (d < legs) return [-r, d];
    d -= legs;
    if (d < arc) { const a = PI - d / r; return [Math.cos(a) * r, wall + Math.sin(a) * r]; }
    return [r, wall - (d - arc)];
  };

  function sweep(nu, nv, point) {
    const positions = [], index = [];
    for (let j = 0; j <= nv; j++) {
      const fr = frameAt((j / nv) * length);
      for (let i = 0; i <= nu; i++) {
        const [x, y, along = 0] = point(i / nu, j / nv, fr);
        positions.push(fr.p.x + fr.r.x * x + fr.t.x * along, y, fr.p.z + fr.r.z * x + fr.t.z * along);
      }
    }
    for (let j = 0; j < nv; j++) {
      for (let i = 0; i < nu; i++) {
        const a = j * (nu + 1) + i, b = a + nu + 1;
        index.push(a, a + 1, b, a + 1, b + 1, b);
      }
    }
    const g = new THREE.BufferGeometry();
    g.setAttribute('position', new THREE.Float32BufferAttribute(positions, 3));
    g.setIndex(index);
    g.computeVertexNormals();
    return g;
  }

  /** Outer rock radius: craggy, tapering a little at both mouths. */
  const rock = (u, d) => {
    const a = PI * (1 - u);
    const mouth = smoothstep(0, 12, Math.min(d, length - d));
    const w = lerp(6.4, 10.5, mouth) + (fbm2(d * 0.09 + 3, u * 2.1, 4) - 0.5) * 5.5;
    const h = lerp(9.0, 11.6, mouth) + (fbm2(d * 0.13 + 11, u * 3.3, 4) - 0.5) * 5.0;
    const crag = 1 + (valueNoise2(d * 0.55, u * 17) - 0.5) * 0.17;
    const cx = Math.cos(a), cy = Math.max(0, Math.sin(a));
    // squarer than an ellipse, so it reads as rock and not as a pipe
    const x = Math.sign(cx) * Math.abs(cx) ** 0.8 * Math.max(HALF_W + 1.6, w) * crag;
    const y = cy ** 0.82 * Math.max(8.4, h) * crag - 0.25;
    // ledges: each stratum sticks out a different amount
    const course = y * 0.62 + valueNoise2(d * 0.07, u * 3) * 2.4;
    const ledge = 1 + (smoothstep(0.0, 0.75, course - Math.floor(course)) - 0.5) * 0.05 + (fbm2(d * 0.42, u * 28, 3) - 0.5) * 0.2
      + (fbm2(d * 0.16 + 9, u * 9, 3) - 0.5) * 0.24;
    return [x * ledge, y];
  };

  // sandstone: wavy strata, dark joints, grass wherever the top is flat enough to hold soil
  const noise = noiseTexture();
  const lin = (hex) => { const c = new THREE.Color(hex); return vec3(c.r, c.g, c.b); };
  const rockMat = new THREE.MeshStandardNodeMaterial({ roughness: 0.93, side: THREE.DoubleSide });
  const wp = positionWorld;
  const broad = texture(noise, wp.xz.add(wp.y.mul(0.37)).mul(0.013));
  const mid = texture(noise, vec2(wp.x.add(wp.z), wp.y.mul(2.2)).mul(0.047));
  const fine = texture(noise, wp.xz.mul(0.21).add(wp.y.mul(0.17)));
  rockMat.colorNode = Fn(() => {
    const band = wp.y.mul(0.28).add(broad.r.mul(6.5)).add(mid.g.mul(2.6)).add(fine.b.mul(1.2));
    const col = mix(lin(0xb3946f), lin(0x9c7e60), step3(0.2, 0.8, band.fract())).toVar();
    col.assign(mix(col, lin(0xc9b493), step3(0.55, 0.85, broad.g)));
    col.assign(mix(col, lin(0x74655a), step3(0.5, 0.82, mid.r)));
    col.assign(mix(col, lin(0x55503e), step3(0.62, 0.86, fine.g).mul(0.6)));
    col.mulAssign(fine.r.mul(0.5).add(0.74));
    col.mulAssign(step3(0.0, 1.6, wp.y).mul(0.28).add(0.72));
    const turf = step3(0.28, 0.52, normalWorld.y.add(fine.g.sub(0.5).mul(0.5)).add(broad.b.sub(0.5).mul(0.6))).mul(step3(2.6, 4.6, wp.y));
    const growth = mix(mix(lin(0x23381a), lin(0x4c5c2a), mid.b), lin(0x7a7040), step3(0.55, 0.85, broad.r)).mul(fine.b.mul(0.7).add(0.62));
    col.assign(mix(col, growth, turf));
    return col;
  })();
  rockMat.normalNode = bumpMap(texture(noise, vec2(wp.x.add(wp.z.mul(0.8)), wp.y.mul(1.6).add(wp.z.mul(0.3))).mul(0.11)), float(1.6));

  const nv = Math.round(length / 1.5);
  const shell = sweep(110, Math.round(length / 0.65), (u, v) => rock(u, v * length));

  // the two cliff faces: a ring between the arch and the rock, pushed in and out for relief
  const faces = [0, 1].map((end) => {
    const d = end * length;
    const fr = frameAt(d);
    const nu = 56, rings = 7;
    const positions = [], index = [];
    for (let k = 0; k <= rings; k++) {
      for (let i = 0; i <= nu; i++) {
        const u = i / nu;
        const [ix, iy] = inner(u, fr.p.y, 0);
        const [ox, oy] = rock(u, d);
        const t = k / rings;
        const bulge = k === 0 || k === rings ? 0 : (valueNoise2(i * 0.9, k * 2.3 + end * 7) - 0.35) * 1.1;
        const x = lerp(ix, ox, t), y = lerp(iy, oy, t), z = (end ? 1 : -1) * bulge;
        positions.push(fr.p.x + fr.r.x * x + fr.t.x * z, y, fr.p.z + fr.r.z * x + fr.t.z * z);
      }
    }
    for (let k = 0; k < rings; k++) {
      for (let i = 0; i < nu; i++) {
        const a = k * (nu + 1) + i, b = a + nu + 1;
        if (end) index.push(a, b, a + 1, a + 1, b, b + 1);
        else index.push(a, a + 1, b, a + 1, b + 1, b);
      }
    }
    const g = new THREE.BufferGeometry();
    g.setAttribute('position', new THREE.Float32BufferAttribute(positions, 3));
    g.setIndex(index);
    g.computeVertexNormals();
    return g;
  });

  const rockMesh = new THREE.Mesh(mergeGeometries([shell, ...faces]), rockMat);
  rockMesh.castShadow = true;
  rockMesh.receiveShadow = true;
  scene.add(rockMesh);

  // ---------------------------------------------------------------- inside
  const GLOWS = [0x35e0ff, 0xff3fb4, 0xffc21f, 0x7dff5a, 0x9b6bff, 0xff6a2a];
  const rings = [];
  for (let d = 6; d < length - 5; d += 4.4) rings.push({ d, colour: new THREE.Color(GLOWS[rings.length % GLOWS.length]) });
  const bore = sweep(28, nv * 2, (u, v) => {
    const fr = frameAt(v * length);
    const rough = (valueNoise2(u * 40, v * length * 0.9) - 0.5) * 0.3;
    const [x, y] = inner(u, fr.p.y, rough * (u > 0.02 && u < 0.98 ? 1 : 0));
    return [x, y];
  });
  const spill = new Float32Array(bore.attributes.position.count * 3);
  const rows = nv * 2, columns = 28;
  for (let j = 0; j <= rows; j++) {
    const d = (j / rows) * length;
    const c = new THREE.Color(0, 0, 0);
    for (const ring of rings) c.add(ring.colour.clone().multiplyScalar(Math.exp(-((d - ring.d) ** 2) / 1.5)));
    for (let i = 0; i <= columns; i++) c.toArray(spill, (j * (columns + 1) + i) * 3);
  }
  bore.setAttribute('spill', new THREE.BufferAttribute(spill, 3));
  const boreMat = new THREE.MeshStandardNodeMaterial({ color: 0x4a3524, roughness: 0.95, side: THREE.DoubleSide, flatShading: true });
  boreMat.emissiveNode = attribute('spill', 'vec3').mul(texture(noise, wp.xz.add(wp.y).mul(0.19)).r.mul(0.16).add(0.015));
  boreMat.aoNode = tunnelAO;
  const boreMesh = new THREE.Mesh(bore, boreMat);
  boreMesh.receiveShadow = true;
  boreMesh.castShadow = true;
  scene.add(boreMesh);

  const lamps = new Parts();
  // arches of light
  for (const { d, colour } of rings) {
    const fr = frameAt(d);
    let prev = null;
    for (let i = 0; i <= 22; i++) {
      const [x, y] = inner(i / 22, fr.p.y, -0.22);
      const point = [fr.p.x + fr.r.x * x, y, fr.p.z + fr.r.z * x];
      if (prev && i > 1 && i < 22) lamps.push(strut(prev, point, 0.055, 5), colour, { glow: 2.6, rough: 0.3 });
      prev = point;
    }
  }
  // running strips at knee height
  for (let d = 2; d < length - 2; d += 2.2) {
    const fr = frameAt(d);
    for (const side of [-1, 1]) {
      const x = side * (HALF_W - 0.14);
      lamps.push(new THREE.SphereGeometry(0.07, 6, 4), 0xfff2c4, { glow: 2.2, at: [fr.p.x + fr.r.x * x, fr.p.y + 0.35, fr.p.z + fr.r.z * x] });
    }
  }
  scene.add(lamps.mesh({ cast: false, receive: false }));

  // ---------------------------------------------------------------- portals
  const portal = new Parts();
  const rng = new Rng(88);
  for (const end of [0, 1]) {
    const d = end ? length : 0;
    const fr = frameAt(d);
    const out = end ? 1 : -1;
    const yaw = Math.atan2(fr.t.x, fr.t.z);
    const at = (x, y, z = 0) => [fr.p.x + fr.r.x * x + fr.t.x * z * out, y, fr.p.z + fr.r.z * x + fr.t.z * z * out];
    // voussoirs round the arch
    for (let i = 0; i <= 26; i++) {
      const [x, y] = inner(i / 26, fr.p.y, 0.34);
      const [x2, y2] = inner(Math.min(1, i / 26 + 0.02), fr.p.y, 0.34);
      const tilt = Math.atan2(y2 - y, x2 - x);
      const g = new THREE.BoxGeometry(0.62, 0.68 + rng.range(-0.08, 0.1), 0.9);
      g.rotateZ(-tilt);
      portal.push(g, rng.pick([0x8d8678, 0x9c9486, 0x7f786c]), { rough: 0.95, rotate: [0, yaw], at: at(x, y, 0.35) });
    }
    // timber frame and lanterns
    const top = fr.p.y + SPRING + HALF_W + 0.9;
    for (const x of [-HALF_W - 0.95, HALF_W + 0.95]) {
      portal.push(strut(at(x, 0, 0.7), at(x * 0.97, top - 0.6, 0.7), 0.24, 7), 0x7a4a24, { rough: 0.9 });
      portal.push(new THREE.BoxGeometry(0.42, 0.55, 0.42), 0xffc866, { glow: 1.5, rotate: [0, yaw], at: at(x * 0.9, fr.p.y + 1.9, 1.15) });
      portal.push(new THREE.ConeGeometry(0.4, 0.28, 4), 0x2f2a24, { rotate: [0, yaw + PI / 4], at: at(x * 0.9, fr.p.y + 2.33, 1.15) });
    }
    portal.push(strut(at(-HALF_W - 1.45, top - 0.35, 0.75), at(HALF_W + 1.45, top - 0.35, 0.75), 0.3, 7), 0x8a5428, { rough: 0.9 });
  }
  // boulders at the feet of the mound
  const boulders = [];
  const boulder = new THREE.IcosahedronGeometry(1, 2);
  const bp = boulder.attributes.position;
  for (let i = 0; i < bp.count; i++) {
    const k = 0.72 + valueNoise2(bp.getX(i) * 3.1 + 5, bp.getY(i) * 2.7 + bp.getZ(i) * 1.9) * 0.55;
    bp.setXYZ(i, bp.getX(i) * k, bp.getY(i) * k, bp.getZ(i) * k);
  }
  boulder.computeVertexNormals();
  boulder.deleteAttribute('uv');
  for (let i = 0; i < 90; i++) {
    const d = rng.range(-1, length + 1);
    const clamped = Math.max(0, Math.min(length, d));
    const fr = frameAt(clamped);
    const side = rng.sign();
    const [x] = rock(side < 0 ? 0 : 1, clamped);
    let off = Math.abs(x) + rng.range(-0.6, 1.2);
    if (d < 1 || d > length - 1) off = rng.range(HALF_W + 2.2, HALF_W + 5);
    const size = rng.range(0.35, 1.5);
    const g = boulder.clone();
    g.scale(size, size * rng.range(0.55, 0.9), size);
    g.rotateY(rng.range(0, 6));
    g.translate(fr.p.x + fr.r.x * off * side + fr.t.x * (d - clamped), size * 0.3, fr.p.z + fr.r.z * off * side + fr.t.z * (d - clamped));
    boulders.push(g);
  }
  const stones = new THREE.Mesh(mergeGeometries(boulders), rockMat);
  stones.castShadow = true;
  stones.receiveShadow = true;
  scene.add(stones);

  const greenery = plantMaterial({ wind: 0.7, translucency: 0.5 });
  const crown = (geometry, count, scale, spread) => {
    const mesh = new THREE.InstancedMesh(geometry, greenery, count);
    const dummy = new THREE.Object3D();
    for (let i = 0; i < count; i++) {
      const d = rng.range(2, length - 2), u = rng.range(0.5 - spread, 0.5 + spread);
      const fr = frameAt(d);
      const [x, y] = rock(u, d);
      dummy.position.set(fr.p.x + fr.r.x * x * 0.93, y - 0.45, fr.p.z + fr.r.z * x * 0.93);
      dummy.rotation.y = rng.range(0, 6.3);
      dummy.scale.setScalar(rng.range(...scale));
      dummy.updateMatrix();
      mesh.setMatrixAt(i, dummy.matrix);
    }
    mesh.castShadow = true;
    mesh.receiveShadow = true;
    mesh.computeBoundingSphere();
    scene.add(mesh);
  };
  crown(bushGeometry(5).geometry, 240, [0.8, 2.2], 0.4);
  crown(broadGeometry(12, 0, 0.27).geometry, 18, [0.38, 0.62], 0.18);

  // a wood has taken the top of the hill: crowds of young trees in the three greens, clear of the rest of the course
  const wooded = plantMaterial({ wind: 0.4, translucency: 0.2 });
  wooded.alphaTest = 0.34;
  const open = [];
  const probeFrame = { pos: new THREE.Vector3(), tan: new THREE.Vector3(), up: new THREE.Vector3(), right: new THREE.Vector3() };
  for (let s = 0; s < track.length; s += 2) {
    if (s > s0 - 4 && s < s1 + 4) continue;
    track.frame(s, probeFrame);
    open.push(probeFrame.pos.clone());
  }
  const tints = [[1, 1, 1], [0.55, 0.72, 0.95], [1.65, 1.3, 0.62]];
  [farTreeGeometry(51), farTreeGeometry(57), farTreeGeometry(63, true)].forEach(({ geometry }, kind) => {
    const placed = [];
    for (let i = 0; i < 70; i++) {
      const d = rng.range(1, length - 1), u = rng.range(0.14, 0.86);
      const fr = frameAt(d);
      const [x, y] = rock(u, d);
      const scale = rng.range(0.3, 0.66);
      const at = new THREE.Vector3(fr.p.x + fr.r.x * x * 0.9, y - 1.1 - scale, fr.p.z + fr.r.z * x * 0.9);
      if (open.some((p) => Math.hypot(p.x - at.x, p.z - at.z) < 3 * scale + 2 && p.y - 2 < at.y + 7.5 * scale)) continue;
      placed.push([at, scale, rng.range(0, 6.3), rng.int(0, 2)]);
    }
    const mesh = new THREE.InstancedMesh(geometry, wooded, placed.length);
    const dummy = new THREE.Object3D(), tint = new THREE.Color();
    placed.forEach(([at, scale, turn, family], i) => {
      dummy.position.copy(at);
      dummy.rotation.y = turn;
      dummy.scale.setScalar(scale);
      dummy.updateMatrix();
      mesh.setMatrixAt(i, dummy.matrix);
      mesh.setColorAt(i, tint.setRGB(...tints[family]));
    });
    mesh.castShadow = true;
    mesh.receiveShadow = true;
    mesh.computeBoundingSphere();
    scene.add(mesh);
  });
  scene.add(portal.mesh({ name: 'portals' }));

  // dark ballast floor
  const floor = sweep(4, nv, (u) => [lerp(-HALF_W, HALF_W, u), 0.06]);
  const floorMat = new THREE.MeshStandardNodeMaterial({ color: 0x2b231c, roughness: 1, side: THREE.DoubleSide });
  floorMat.aoNode = tunnelAO;
  const floorMesh = new THREE.Mesh(floor, floorMat);
  floorMesh.receiveShadow = true;
  scene.add(floorMesh);

  const samples = [];
  for (let d = 0; d <= length; d += 2) samples.push(frameAt(d).p);
  const probe = new THREE.Vector3();
  return {
    top: (v) => rock(0.5, v * length)[1],
    frameAt,
    length,
    /** 0 in the open, 1 deep inside the bore: drives the eye's adaptation. */
    depth(position = camera.position) {
      let best = Infinity, at = 0;
      for (let i = 0; i < samples.length; i++) {
        probe.copy(samples[i]);
        probe.y += 1.2;
        const d = probe.distanceToSquared(position);
        if (d < best) { best = d; at = i; }
      }
      if (Math.sqrt(best) > 3.8) return 0;
      const along = at * 2;
      return smoothstep(0.5, 9, Math.min(along, length - along));
    },
  };
}
