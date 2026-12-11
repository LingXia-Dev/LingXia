// Everything that flutters, and everything past the fence: flags and bunting, the entrance arch, the car park,
// roads, the town on the western side, hot-air balloons and birds over the lake.
import * as THREE from 'three/webgpu';
import { Fn, vec3, attribute, positionGeometry, positionLocal, positionPrevious, sin, abs } from 'three/tsl';
import { Parts, paint, paintFaces, strut, bake } from '../core/kit.js';
import { canvasTexture } from '../core/textures.js';
import { G, QUALITY } from '../core/gpu.js';
import { Rng, PI, TAU, fbm2 } from '../core/math.js';
import { RIDES, PLAZAS, LAKE, lakeSDF, heightAt, SIGHTLINES } from './map.js';

const BRIGHT = [0xe5383b, 0x1f7ae0, 0xffc400, 0x2bb673, 0xff7a1a, 0xff5fa2, 0x7a4fd8, 0x14b8c4];
const WHITE = 0xf6f4ee, GOLD = 0xf2b632;

// ---------------------------------------------------------------- flags and bunting
function fluttering(list) {
  const material = new THREE.MeshStandardNodeMaterial({ roughness: 0.7, side: THREE.DoubleSide });
  const colour = attribute('color', 'vec3');
  const wave = attribute('wave', 'vec3');      // along the cloth, phase, amplitude
  material.colorNode = colour;
  material.emissiveNode = colour.mul(0.12);    // thin cloth lets the sun through
  material.positionNode = Fn(() => {
    const u = wave.x, phase = wave.y, amp = wave.z;
    const a = sin(u.mul(6.5).sub(G.time.mul(8.0)).add(phase)).mul(u).mul(amp);
    const b = sin(u.mul(3.5).sub(G.time.mul(5.2)).add(phase.mul(1.7))).mul(u).mul(amp).mul(0.35);
    const p = positionGeometry.add(vec3(0, b, a));
    positionPrevious.assign(p);
    return p;
  })();
  const mesh = new THREE.Mesh(bake(list), material);
  mesh.castShadow = false;
  mesh.frustumCulled = false;
  return mesh;
}

function cloth(geometry, colour, along, phase, amp) {
  const g = paint(geometry, colour);
  g.deleteAttribute('surf');
  const pos = g.attributes.position;
  const wave = new Float32Array(pos.count * 3);
  for (let i = 0; i < pos.count; i++) wave.set([along(pos.getX(i), pos.getY(i), pos.getZ(i)), phase, amp], i * 3);
  g.setAttribute('wave', new THREE.BufferAttribute(wave, 3));
  return g;
}

function flags({ scene, clearOfTrack }) {
  const rng = new Rng(121);
  const poles = new Parts();
  const cloths = [];
  const pole = (x, z, h = rng.range(6.5, 9)) => {
    if (lakeSDF(x, z) < 1.5 || !clearOfTrack(x, z, 1.8, h + 0.5, 1.5) || SIGHTLINES.some(([sx, sz, r]) => Math.hypot(x - sx, z - sz) < r + 1)) return;
    const colour = rng.pick(BRIGHT);
    const phase = rng.range(0, 9);
    poles.push(new THREE.CylinderGeometry(0.045, 0.075, h, 8), WHITE, { rough: 0.35, at: [x, h / 2, z] });
    poles.push(new THREE.SphereGeometry(0.12, 10, 8), GOLD, { metal: 0.85, rough: 0.25, at: [x, h + 0.1, z] });
    const flag = new THREE.PlaneGeometry(1.7, 1.05, 12, 3).translate(x + 0.92, h - 0.6, z);
    cloths.push(cloth(flag, colour, (px) => (px - x - 0.07) / 1.7, phase, 0.24));
  };
  for (const p of PLAZAS) {
    const n = Math.max(3, Math.round(p.r * 0.38));
    for (let i = 0; i < n; i++) {
      const a = (i / n) * TAU + 0.35;
      pole(p.x + Math.cos(a) * (p.r + 0.9), p.z + Math.sin(a) * (p.r + 0.9));
    }
  }
  for (let i = 0; i < 22; i++) {
    const a = (i / 22) * TAU;
    pole(LAKE.x + Math.cos(a) * (LAKE.rx + 6.5), LAKE.z + Math.sin(a) * (LAKE.rz + 6.5), 7);
  }

  // bunting: two posts and a sagging string of pennants
  const string = (ax, az, bx, bz, h = 5.4) => {
    const len = Math.hypot(bx - ax, bz - az);
    const dx = (bx - ax) / len, dz = (bz - az) / len;
    for (const [x, z] of [[ax, az], [bx, bz]]) poles.push(new THREE.CylinderGeometry(0.06, 0.09, h + 0.2, 8), WHITE, { rough: 0.35, at: [x, (h + 0.2) / 2, z] });
    const sag = (t) => h - Math.sin(t * PI) * len * 0.055;
    const n = Math.floor(len / 0.55);
    let colour = rng.int(0, 7);
    for (let i = 0; i < n; i++) {
      const t = (i + 0.5) / n;
      const x = ax + dx * len * t, z = az + dz * len * t, y = sag(t);
      const g = new THREE.BufferGeometry();
      g.setAttribute('position', new THREE.Float32BufferAttribute([x - dx * 0.2, y, z - dz * 0.2, x + dx * 0.2, y, z + dz * 0.2, x, y - 0.52, z], 3));
      g.computeVertexNormals();
      cloths.push(cloth(g, BRIGHT[(colour + i) % 8], (px, py) => (y - py) / 0.52, i * 0.9, 0.1));
    }
    for (let i = 0; i < 12; i++) {
      const t0 = i / 12, t1 = (i + 1) / 12;
      poles.push(strut([ax + dx * len * t0, sag(t0), az + dz * len * t0], [ax + dx * len * t1, sag(t1), az + dz * len * t1], 0.012, 3), 0x3a3f47);
    }
  };
  for (let z = -4; z <= 100; z += 17) string(-51.5, z, -38.5, z);
  for (let x = 9; x <= 27; x += 9) string(x, 144.5, x + 4, 156);
  for (let z = -108; z <= -40; z += 17) string(-52.5, z - 20, -37, z - 20, 5.8);

  scene.add(poles.mesh({ name: 'flagpoles' }));
  scene.add(fluttering(cloths));
}

// ---------------------------------------------------------------- the front gate
function gate({ scene }) {
  const { x, z } = RIDES.gate;
  const p = new Parts();
  for (const side of [-1, 1]) {
    const tx = x + side * 9;
    p.list.push(paintFaces(new THREE.CylinderGeometry(2.1, 2.4, 9, 24, 6), (c) => (Math.floor((c.y + 20) / 1.5) % 2 ? 0xffc93c : 0xff6a3a), { rough: 0.6, at: [tx, 4.5, z] }));
    p.push(new THREE.CylinderGeometry(2.6, 2.6, 0.5, 24), WHITE, { rough: 0.5, at: [tx, 9.2, z] });
    p.list.push(paintFaces(new THREE.ConeGeometry(2.7, 3.6, 24), (c) => (Math.floor((Math.atan2(c.z, c.x) / TAU + 1) * 12) % 2 ? 0xe5383b : WHITE), { rough: 0.55, at: [tx, 11.25, z] }));
    p.push(new THREE.CylinderGeometry(0.06, 0.06, 2, 6), GOLD, { metal: 0.8, at: [tx, 13.9, z] });
    p.push(new THREE.ConeGeometry(0.5, 1.5, 3), 0x1f7ae0, { rotate: [0, 0, -PI / 2], scale: [1, 1, 0.05], at: [tx + 0.8, 14.5, z] });
    for (let k = 0; k < 4; k++) {
      const bx = x + side * (13.5 + k * 3.2);
      p.push(new THREE.BoxGeometry(2.6, 2.6, 2.4), BRIGHT[(k + (side > 0 ? 4 : 0)) % 8], { rough: 0.55, at: [bx, 1.3, z] });
      p.push(new THREE.ConeGeometry(2.1, 1.1, 4), WHITE, { rough: 0.6, rotate: [0, PI / 4], at: [bx, 3.15, z] });
      p.push(new THREE.BoxGeometry(1.5, 0.9, 0.1), 0x23303f, { rough: 0.15, metal: 0.3, at: [bx, 1.65, z + 1.2] });
    }
  }
  p.push(new THREE.TorusGeometry(8.2, 0.55, 12, 80, PI), 0xe5383b, { rough: 0.4, scale: [1, 0.62, 1], at: [x, 7.2, z] });
  p.push(new THREE.TorusGeometry(7.1, 0.22, 8, 80, PI), WHITE, { rough: 0.4, scale: [1, 0.6, 1], at: [x, 7.1, z] });
  // sunburst
  for (let i = 0; i <= 12; i++) {
    const a = (i / 12) * PI;
    p.push(new THREE.ConeGeometry(0.34, 2.2, 6), i % 2 ? 0xffb300 : 0xffd740, { rough: 0.35, metal: 0.3, rotate: [0, 0, a - PI / 2], at: [x + Math.cos(a) * 3.0, 13.2 + Math.sin(a) * 3.0, z] });
  }
  p.push(new THREE.CylinderGeometry(2.0, 2.0, 0.5, 40), 0xffd740, { rough: 0.3, metal: 0.35, rotate: [PI / 2], at: [x, 13.2, z] });
  for (let i = 0; i <= 30; i++) {
    const a = (i / 30) * PI;
    for (const dz of [-0.62, 0.62]) p.push(new THREE.SphereGeometry(0.14, 8, 6), 0xfff2b8, { glow: -1.8, at: [x + Math.cos(a) * 8.2, 7.2 + Math.sin(a) * 8.2 * 0.62, z + dz] });
  }
  scene.add(p.mesh({ name: 'gate' }));

  const board = canvasTexture(1024, 176, (g) => {
    g.fillStyle = '#145fb8';
    g.fillRect(0, 0, 1024, 176);
    g.strokeStyle = '#ffd34a';
    g.lineWidth = 12;
    g.strokeRect(12, 12, 1000, 152);
    g.fillStyle = '#fff7df';
    g.font = '900 100px "Trebuchet MS", "Segoe UI", sans-serif';
    g.textAlign = 'center';
    g.textBaseline = 'middle';
    g.fillText('SUNBURST PARK', 512, 94, 940);
  });
  const mat = new THREE.MeshStandardNodeMaterial({ map: board, roughness: 0.45 });
  for (const side of [1, -1]) {
    const sign = new THREE.Mesh(new THREE.PlaneGeometry(13, 2.24), mat);
    sign.position.set(x, 9.6, z + side * 0.66);
    sign.rotation.y = side > 0 ? 0 : PI;
    scene.add(sign);
  }
}

// ---------------------------------------------------------------- car park, roads, town
function ribbon(points, width, lift = 0.08) {
  const positions = [], index = [];
  let row = 0;
  for (let i = 1; i < points.length; i++) {
    const [ax, az] = points[i - 1], [bx, bz] = points[i];
    const len = Math.hypot(bx - ax, bz - az);
    const steps = Math.max(1, Math.ceil(len / 6));
    const nx = -(bz - az) / len, nz = (bx - ax) / len;
    for (let k = 0; k <= steps; k++) {
      const t = k / steps;
      const x = ax + (bx - ax) * t, z = az + (bz - az) * t;
      for (const side of [-1, 1]) positions.push(x + nx * side * width / 2, heightAt(x + nx * side * width / 2, z + nz * side * width / 2) + lift, z + nz * side * width / 2);
      if (k > 0) index.push((row - 1) * 2, row * 2, (row - 1) * 2 + 1, (row - 1) * 2 + 1, row * 2, row * 2 + 1);
      row++;
    }
  }
  const g = new THREE.BufferGeometry();
  g.setAttribute('position', new THREE.Float32BufferAttribute(positions, 3));
  g.setIndex(index);
  g.computeVertexNormals();
  return g;
}

function outside({ scene }) {
  const rng = new Rng(131);
  const p = new Parts();
  // roads
  const roads = [
    [[-64, 170], [-64, 200]], [[-200, 338], [90, 338]], [[-60, 338], [-40, 460], [-90, 620], [-70, 900], [-130, 1400]],
    [[-200, 338], [-245, 240], [-250, 90], [-300, -20], [-420, -60], [-760, -110], [-1300, -150]],
    [[90, 338], [220, 300], [380, 190], [700, 140], [1400, 60]],
    [[-215, -20], [-440, -20]], [[-250, -90], [-420, -95]], [[-250, 45], [-420, 50]],
  ];
  for (const r of roads) {
    p.push(ribbon(r, 7.5), 0x6b6a6e, { rough: 0.95 });
    p.push(ribbon(r, 0.22, 0.13), 0xe8e2c8, { rough: 0.8 });
  }
  // the car park and its lines
  p.push(new THREE.BoxGeometry(268, 0.1, 136), 0x74737a, { rough: 0.95, at: [-55, 0.0, 262] });
  const cars = [];
  for (let row = 0; row < 9; row++) {
    const z = 206 + row * 14;
    for (let x = -184; x <= 74; x += 3.1) {
      p.push(new THREE.BoxGeometry(0.12, 0.04, 5.4), 0xdedacb, { at: [x - 1.55, 0.07, z] });
      if (Math.abs(x + 64) > 6 && rng.chance(0.68)) cars.push([x + rng.range(-0.15, 0.15), z + rng.range(-0.3, 0.3), rng.chance(0.5) ? 0 : PI]);
    }
  }
  // a fence round the park
  for (let x = -196; x <= 196; x += 2.6) {
    if (Math.abs(x + 64) < 30) continue;
    p.push(new THREE.BoxGeometry(0.12, 1.7, 0.12), 0x2f6b4f, { at: [x, 0.85, 183] });
  }
  for (const y of [0.55, 1.45]) {
    p.push(new THREE.BoxGeometry(102, 0.08, 0.08), 0x2f6b4f, { at: [-145, y, 183] });
    p.push(new THREE.BoxGeometry(230, 0.08, 0.08), 0x2f6b4f, { at: [81, y, 183] });
  }
  scene.add(p.mesh({ name: 'roads', cast: false }));

  // cars: body takes the instance colour, glass and tyres stay dark
  const car = new Parts();
  car.push(new THREE.BoxGeometry(1.85, 0.62, 4.3), 0xffffff, { rough: 0.3, at: [0, 0.68, 0] });
  car.push(new THREE.BoxGeometry(1.7, 0.56, 2.2), 0x33414f, { rough: 0.1, metal: 0.4, at: [0, 1.24, 0.25] });
  car.push(new THREE.BoxGeometry(1.72, 0.09, 1.7), 0xffffff, { rough: 0.3, at: [0, 1.55, 0.35] });
  for (const wx of [-0.88, 0.88]) for (const wz of [-1.4, 1.4]) car.push(new THREE.CylinderGeometry(0.36, 0.36, 0.26, 10), 0x17181b, { rough: 0.9, rotate: [0, 0, PI / 2], at: [wx, 0.36, wz] });
  const carMat = new THREE.MeshStandardNodeMaterial({ vertexColors: true, roughness: 0.32, metalness: 0.25 });
  const paints = [0xd8dce2, 0xd8dce2, 0x2b2f36, 0xc9262c, 0x1f5fc4, 0xf2f2f2, 0x8a939e, 0xf0a400, 0x1f8a5c];
  const dummy = new THREE.Object3D(), c = new THREE.Color();
  const carMesh = new THREE.InstancedMesh(car.geometry(), carMat, cars.length);
  cars.forEach(([x, z, ry], i) => {
    dummy.position.set(x, 0.05, z);
    dummy.rotation.set(0, ry, 0);
    dummy.updateMatrix();
    carMesh.setMatrixAt(i, dummy.matrix);
    carMesh.setColorAt(i, c.set(rng.pick(paints)));
  });
  carMesh.computeBoundingSphere();
  carMesh.layers.set(1);
  scene.add(carMesh);

  // the town: painted houses under terracotta roofs, a church and a water tower
  const wall = new THREE.BoxGeometry(1, 1, 1).translate(0, 0.5, 0);
  const roofShape = new THREE.Shape([new THREE.Vector2(-0.58, 0), new THREE.Vector2(0.58, 0), new THREE.Vector2(0, 0.55)]);
  const roof = new THREE.ExtrudeGeometry(roofShape, { depth: 1.1, bevelEnabled: false }).translate(0, 0, -0.55);
  const houses = [];
  const place = (x, z, ry) => houses.push([x, heightAt(x, z), z, ry, rng.range(6, 11), rng.range(3, 5.5), rng.range(7, 13)]);
  for (let gx = -415; gx <= -268; gx += 17) {
    for (let gz = -118; gz <= 78; gz += 19) {
      if ([-20, -92, 47].some((rz) => Math.abs(gz - rz) < 10) || rng.chance(0.18)) continue;
      place(gx + rng.range(-3, 3), gz + rng.range(-3, 3), rng.int(0, 1) * (PI / 2) + rng.range(-0.1, 0.1));
    }
  }
  for (let i = 0; i < 90; i++) {
    const a = rng.range(0, TAU), r = rng.range(380, 900);
    const x = 10 + Math.cos(a) * r, z = -20 + Math.sin(a) * r;
    if (fbm2(x * 0.011 + 3, z * 0.011 - 9, 3, 21) > 0.5) continue;
    for (let k = 0; k < rng.int(1, 4); k++) place(x + rng.range(-24, 24), z + rng.range(-24, 24), rng.range(0, PI));
  }
  const walls = new THREE.InstancedMesh(wall, new THREE.MeshStandardNodeMaterial({ roughness: 0.85 }), houses.length);
  const roofs = new THREE.InstancedMesh(roof, new THREE.MeshStandardNodeMaterial({ roughness: 0.8 }), houses.length);
  const wallPaint = [0xf2e6cf, 0xe9f0f4, 0xf4d3b0, 0xcfe3d2, 0xf2c4c0, 0xffffff];
  const roofPaint = [0xb4533a, 0xc8694a, 0x8d4636, 0x5d6b7c, 0xa9603c];
  houses.forEach(([x, y, z, ry, w, h, d], i) => {
    dummy.position.set(x, y - 0.1, z);
    dummy.rotation.set(0, ry, 0);
    dummy.scale.set(w, h, d);
    dummy.updateMatrix();
    walls.setMatrixAt(i, dummy.matrix);
    walls.setColorAt(i, c.set(rng.pick(wallPaint)));
    dummy.position.y = y - 0.1 + h;
    dummy.scale.set(w, h * 0.95, d);
    dummy.updateMatrix();
    roofs.setMatrixAt(i, dummy.matrix);
    roofs.setColorAt(i, c.set(rng.pick(roofPaint)));
  });
  for (const m of [walls, roofs]) { m.computeBoundingSphere(); m.layers.set(1); scene.add(m); }

  const landmarks = new Parts();
  const base = heightAt(-345, -48);
  landmarks.push(new THREE.BoxGeometry(7, 20, 7), 0xf0e6d2, { at: [-345, base + 10, -48] });
  landmarks.push(new THREE.ConeGeometry(5.4, 13, 4), 0x5d6b7c, { rotate: [0, PI / 4], at: [-345, base + 26.5, -48] });
  landmarks.push(new THREE.CylinderGeometry(7, 7, 8, 18), 0xdfe8ee, { at: [-300, 26, -150] });
  landmarks.push(new THREE.ConeGeometry(7.4, 3, 18), 0xc9262c, { at: [-300, 31.5, -150] });
  for (let i = 0; i < 4; i++) landmarks.push(strut([-300 + Math.cos(i * PI / 2 + PI / 4) * 6, 0, -150 + Math.sin(i * PI / 2 + PI / 4) * 6], [-300 + Math.cos(i * PI / 2 + PI / 4) * 4.5, 22, -150 + Math.sin(i * PI / 2 + PI / 4) * 4.5], 0.4, 6), 0xb9c0ca);
  const lm = landmarks.mesh({ name: 'landmarks', cast: false });
  lm.layers.set(1);
  scene.add(lm);
}

// ---------------------------------------------------------------- balloons in the sky
function hotAir({ scene, updates }) {
  const profile = [[1.6, 0], [2.4, 1.6], [5.2, 5], [6.8, 8.4], [6.4, 11.4], [4.6, 13.6], [2.2, 14.8], [0.05, 15.1]].map(([r, y]) => new THREE.Vector2(r, y));
  const balloons = [
    { at: [-260, 96, -380], colours: [0xe5383b, 0xffc400, 0xff7a1a], s: 1.15 },
    { at: [330, 130, -250], colours: [0x1f7ae0, 0xffffff, 0x14b8c4], s: 1.0 },
    { at: [190, 70, -520], colours: [0x7a4fd8, 0xff5fa2, 0xffd740], s: 1.3 },
  ].map((spec, n) => {
    const p = new Parts();
    p.list.push(paintFaces(new THREE.LatheGeometry(profile, 32), (c) => spec.colours[Math.floor((Math.atan2(c.z, c.x) / TAU + 1) * 16) % spec.colours.length], { rough: 0.65, glow: 0.06 }));
    p.push(new THREE.BoxGeometry(1.7, 1.4, 1.7), 0x8a5a2c, { rough: 0.95, at: [0, -3.2, 0] });
    for (const [x, z] of [[-0.8, -0.8], [0.8, -0.8], [-0.8, 0.8], [0.8, 0.8]]) p.push(strut([x, -2.5, z], [x * 1.7, 0.1, z * 1.7], 0.05, 4), 0x4a3524);
    const mesh = p.mesh({ name: 'balloon', double: true, cast: false });
    mesh.scale.setScalar(spec.s);
    mesh.layers.set(1);
    scene.add(mesh);
    return { mesh, at: spec.at, phase: n * 2.1 };
  });
  updates.push((dt, time) => {
    for (const b of balloons) {
      b.mesh.position.set(b.at[0] + Math.sin(time * 0.017 + b.phase) * 26, b.at[1] + Math.sin(time * 0.11 + b.phase) * 4, b.at[2] + Math.cos(time * 0.013 + b.phase) * 18);
      b.mesh.rotation.y = time * 0.03 + b.phase;
    }
  });
}

// ---------------------------------------------------------------- birds over the water
function birds({ scene, updates }) {
  const n = QUALITY.name === 'high' ? 34 : 14;
  const g = new THREE.BufferGeometry();
  g.setAttribute('position', new THREE.Float32BufferAttribute([
    0, 0, -0.22, 0, 0, 0.18, -0.85, 0, 0.08,
    0, 0, 0.18, 0, 0, -0.22, 0.85, 0, 0.08,
    0, 0.02, -0.42, -0.07, 0, -0.1, 0.07, 0, -0.1,
  ], 3));
  g.computeVertexNormals();
  const phase = new Float32Array(n);
  const rng = new Rng(141);
  for (let i = 0; i < n; i++) phase[i] = rng.range(0, 9);
  g.setAttribute('phase', new THREE.InstancedBufferAttribute(phase, 1));
  const material = new THREE.MeshStandardNodeMaterial({ color: 0xf7f8fa, roughness: 0.8, side: THREE.DoubleSide });
  material.emissiveNode = vec3(0.12, 0.13, 0.15);
  const mesh = new THREE.InstancedMesh(g, material, n);
  // wingbeat: the further from the body, the further the tip travels
  material.positionNode = Fn(() => {
    const flap = sin(G.time.mul(7.0).add(attribute('phase', 'float'))).mul(0.55).add(0.1);
    const lifted = positionLocal.add(vec3(0, abs(positionGeometry.x).mul(flap), 0)).toVar();
    positionPrevious.assign(lifted);
    return lifted;
  })();
  mesh.frustumCulled = false;
  mesh.layers.set(1);
  scene.add(mesh);
  const flock = Array.from({ length: n }, (_, i) => {
    const group = i < n * 0.6 ? [LAKE.x, 26, LAKE.z, 34] : [-30, 52, -90, 46];
    return { cx: group[0] + rng.range(-6, 6), cy: group[1] + rng.range(-5, 5), cz: group[2] + rng.range(-6, 6), r: group[3] + rng.range(-10, 6), a: rng.range(0, TAU), w: rng.range(0.16, 0.24) };
  });
  const dummy = new THREE.Object3D();
  updates.push((dt, time) => {
    flock.forEach((b, i) => {
      const a = b.a + time * b.w;
      dummy.position.set(b.cx + Math.cos(a) * b.r, b.cy + Math.sin(time * 0.6 + b.a) * 1.8, b.cz + Math.sin(a) * b.r);
      dummy.rotation.set(0, -a, 0.22);
      dummy.scale.setScalar(0.75);
      dummy.updateMatrix();
      mesh.setMatrixAt(i, dummy.matrix);
    });
    mesh.instanceMatrix.needsUpdate = true;
  });
}

export function createDecor(ctx) {
  flags(ctx);
  gate(ctx);
  outside(ctx);
  hotAir(ctx);
  birds(ctx);
}
