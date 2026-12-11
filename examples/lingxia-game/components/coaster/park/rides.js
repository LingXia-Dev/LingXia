// The rest of the funfair: a big wheel, a carousel with galloping horses, chair swings, a drop tower, the circus
// tent and the teacups. Everything that moves, moves.
import * as THREE from 'three/webgpu';
import { Parts, paint, paintFaces, strut, kitMaterial } from '../core/kit.js';
import { ellipsoid, limb, blend, surfaceNets } from '../core/sdf.js';
import { RIDES } from './map.js';
import { seatedFigure } from '../people/body.js';
import { Rng, PI, TAU } from '../core/math.js';

const BRIGHT = [0xe5383b, 0x1f7ae0, 0xffc400, 0x2bb673, 0xff7a1a, 0xff5fa2, 0x7a4fd8, 0x14b8c4];
const WHITE = 0xf6f4ee, GOLD = 0xf2b632, RED = 0xd92b30;

/** A small seated person, origin at the seat, facing +z (the way the ride seats are built). */
function sitter(parts, x, y, z, ry, rng) {
  const matrix = new THREE.Matrix4().makeRotationY(ry + PI).setPosition(x, y + 0.03, z);
  for (const [geometry, colour] of seatedFigure(rng)) parts.push(geometry, colour, { rough: 0.82, matrix });
}

// ---------------------------------------------------------------- the big wheel
function ferrisWheel(ctx) {
  const { scene, updates } = ctx;
  const { x, z } = RIDES.ferris;
  const R = 23, HUB = 27, SEATS = 20;
  const rng = new Rng(61);

  const stand = new Parts();
  for (const dz of [-3.4, 3.4]) {
    for (const dx of [-12, 12]) {
      stand.push(strut([x + dx, 0, z + dz * 1.5], [x, HUB, z + dz * 0.72], 0.48, 12), WHITE, { rough: 0.4 });
      stand.push(new THREE.BoxGeometry(2.4, 0.7, 2.4), 0xbfb8ab, { rough: 0.9, at: [x + dx, 0.3, z + dz * 1.5] });
    }
    stand.push(strut([x - 6.2, HUB * 0.49, z + dz * 1.11], [x + 6.2, HUB * 0.49, z + dz * 1.11], 0.22), WHITE, { rough: 0.4 });
    stand.push(strut([x - 12, 0.5, z + dz * 1.5], [x + 6.2, HUB * 0.49, z + dz * 1.11], 0.1), WHITE);
    stand.push(strut([x + 12, 0.5, z + dz * 1.5], [x - 6.2, HUB * 0.49, z + dz * 1.11], 0.1), WHITE);
  }
  stand.push(new THREE.CylinderGeometry(1.25, 1.25, 6.4, 24), RED, { rough: 0.35, rotate: [PI / 2], at: [x, HUB, z] });
  // boarding deck with steps and a striped skirt
  stand.push(new THREE.BoxGeometry(15, 0.4, 7), 0xcaa06a, { rough: 0.85, at: [x, 2.0, z] });
  for (let i = 0; i < 15; i++) stand.push(new THREE.BoxGeometry(1, 1.9, 7.04), i % 2 ? WHITE : RED, { rough: 0.6, at: [x - 7 + i, 0.9, z] });
  for (let i = 0; i < 5; i++) stand.push(new THREE.BoxGeometry(2.6, 0.4, 0.55), 0xb08a58, { rough: 0.85, at: [x - 4, 1.7 - i * 0.4, z + 3.8 + i * 0.5] });
  scene.add(stand.mesh());

  const wheel = new THREE.Group();
  wheel.position.set(x, HUB, z);
  scene.add(wheel);
  const parts = new Parts();
  for (const dz of [-1.7, 1.7]) {
    parts.push(new THREE.TorusGeometry(R, 0.2, 8, 140), WHITE, { rough: 0.35, at: [0, 0, dz] });
    parts.push(new THREE.TorusGeometry(R * 0.72, 0.1, 6, 120), 0x1f7ae0, { rough: 0.35, at: [0, 0, dz] });
    parts.push(new THREE.TorusGeometry(R * 0.3, 0.1, 6, 72), RED, { rough: 0.35, at: [0, 0, dz] });
    for (let i = 0; i < SEATS; i++) {
      const a = (i / SEATS) * TAU, b = ((i + 0.5) / SEATS) * TAU;
      parts.push(strut([0, 0, dz * 1.35], [Math.cos(a) * R, Math.sin(a) * R, dz], 0.09, 6), WHITE, { rough: 0.35 });
      parts.push(strut([Math.cos(a) * R * 0.72, Math.sin(a) * R * 0.72, dz], [Math.cos(b) * R, Math.sin(b) * R, dz], 0.05, 5), WHITE);
      parts.push(strut([Math.cos(b) * R, Math.sin(b) * R, dz], [Math.cos(a + TAU / SEATS) * R * 0.72, Math.sin(a + TAU / SEATS) * R * 0.72, dz], 0.05, 5), WHITE);
    }
  }
  for (let i = 0; i < SEATS; i++) {
    const a = (i / SEATS) * TAU;
    parts.push(strut([Math.cos(a) * R, Math.sin(a) * R, -1.7], [Math.cos(a) * R, Math.sin(a) * R, 1.7], 0.14, 8), WHITE, { rough: 0.35 });
  }
  // lamps round the rim
  for (let i = 0; i < 100; i++) {
    const a = (i / 100) * TAU;
    for (const dz of [-1.95, 1.95]) parts.push(new THREE.SphereGeometry(0.14, 6, 4), [0xfff2c0, 0xff9ab0, 0xa8e0ff][i % 3], { glow: -1.6, rough: 0.3, at: [Math.cos(a) * R, Math.sin(a) * R, dz] });
  }
  wheel.add(parts.mesh({ name: 'wheel' }));

  const cabins = [];
  for (let i = 0; i < SEATS; i++) {
    const colour = BRIGHT[i % 6];
    const c = new Parts();
    // hanger, canopy, posts, tub
    c.push(strut([0, 0, -1.5], [0, 0, 1.5], 0.09), 0x9aa2ad, { metal: 0.7, rough: 0.35 });
    c.push(new THREE.ConeGeometry(1.55, 0.7, 12), colour, { rough: 0.35, at: [0, -0.55, 0] });
    c.push(new THREE.CylinderGeometry(1.55, 1.55, 0.12, 12), WHITE, { at: [0, -0.94, 0] });
    for (let k = 0; k < 4; k++) {
      const a = (k / 4) * TAU + PI / 4;
      c.push(strut([Math.cos(a) * 1.18, -2.1, Math.sin(a) * 1.18], [Math.cos(a) * 1.36, -0.95, Math.sin(a) * 1.36], 0.045, 6), WHITE);
    }
    c.push(new THREE.CylinderGeometry(1.28, 1.02, 0.95, 12, 1, true), colour, { rough: 0.35, at: [0, -2.45, 0] });
    c.push(new THREE.TorusGeometry(1.28, 0.07, 6, 24), WHITE, { rotate: [PI / 2], at: [0, -1.98, 0] });
    c.push(new THREE.CylinderGeometry(1.02, 1.02, 0.12, 12), 0x6b7280, { at: [0, -2.92, 0] });
    for (let k = 0; k < 4; k++) {
      if (rng.chance(0.35)) continue;
      const a = (k / 4) * TAU;
      sitter(c, Math.cos(a) * 0.66, -2.55, Math.sin(a) * 0.66, -a - PI / 2, rng);
    }
    const mesh = c.mesh({ double: true, name: 'cabin' });
    scene.add(mesh);
    cabins.push(mesh);
  }
  updates.push((dt, time) => {
    const spin = time * 0.075;
    wheel.rotation.z = spin;
    cabins.forEach((cabin, i) => {
      const a = (i / SEATS) * TAU + spin;
      cabin.position.set(x + Math.cos(a) * R, HUB + Math.sin(a) * R, z);
      cabin.rotation.z = Math.sin(time * 0.9 + i) * 0.03;
    });
  });
}

// ---------------------------------------------------------------- the carousel
function horseGeometry() {
  const field = blend([
    [ellipsoid(0, 0.02, 0.02, 0.2, 0.24, 0.52), 0.02],
    [ellipsoid(0, 0.05, -0.3, 0.19, 0.25, 0.24), 0.1],        // chest
    [ellipsoid(0, 0.06, 0.34, 0.21, 0.24, 0.24), 0.1],        // quarters
    [limb(0, 0.1, -0.36, 0, 0.5, -0.62, 0.145, 0.085), 0.09], // neck
    [limb(0, 0.54, -0.6, 0, 0.36, -0.9, 0.105, 0.058), 0.05], // head
    [limb(-0.055, 0.62, -0.6, -0.08, 0.75, -0.58, 0.035, 0.01), 0.02],
    [limb(0.055, 0.62, -0.6, 0.08, 0.75, -0.58, 0.035, 0.01), 0.02],
    // front legs folded in a gallop
    [limb(-0.12, -0.08, -0.36, -0.13, -0.28, -0.66, 0.085, 0.052), 0.05],
    [limb(-0.13, -0.28, -0.66, -0.13, -0.55, -0.55, 0.05, 0.04), 0.02],
    [limb(0.12, -0.08, -0.36, 0.13, -0.4, -0.52, 0.085, 0.052), 0.05],
    [limb(0.13, -0.4, -0.52, 0.13, -0.6, -0.35, 0.05, 0.04), 0.02],
    // hind legs driving back
    [limb(-0.13, -0.02, 0.36, -0.14, -0.3, 0.6, 0.11, 0.058), 0.06],
    [limb(-0.14, -0.3, 0.6, -0.14, -0.66, 0.55, 0.052, 0.04), 0.02],
    [limb(0.13, -0.02, 0.36, 0.14, -0.36, 0.5, 0.11, 0.058), 0.06],
    [limb(0.14, -0.36, 0.5, 0.14, -0.66, 0.4, 0.052, 0.04), 0.02],
    // mane and tail
    [limb(0, 0.66, -0.58, 0, 0.3, -0.34, 0.06, 0.045), 0.03],
    [limb(0, 0.12, 0.52, 0, 0.06, 0.78, 0.085, 0.07), 0.05],
    [limb(0, 0.06, 0.78, 0, -0.34, 0.86, 0.07, 0.015), 0.04],
  ]);
  return surfaceNets(field, [-0.3, -0.74, -1.02], [0.3, 0.8, 0.95], 0.032);
}

function carousel(ctx) {
  const { scene, updates } = ctx;
  const { x, z } = RIDES.carousel;
  const rng = new Rng(62);
  const R = 8.6;

  const fixed = new Parts();
  fixed.push(new THREE.CylinderGeometry(R + 0.9, R + 1.1, 0.3, 48), 0xd8c7a2, { rough: 0.9, at: [x, 0.15, z] });
  scene.add(fixed.mesh());

  const turn = new THREE.Group();
  turn.position.set(x, 0, z);
  scene.add(turn);
  const p = new Parts();
  p.list.push(paintFaces(new THREE.CylinderGeometry(R, R, 0.5, 64), (c) => (Math.floor((Math.atan2(c.z, c.x) / TAU + 1) * 32) % 2 ? 0xc98b52 : 0xb97b45), { rough: 0.55, at: [0, 0.55, 0] }));
  p.push(new THREE.TorusGeometry(R, 0.12, 8, 96), GOLD, { metal: 0.8, rough: 0.3, rotate: [PI / 2], at: [0, 0.8, 0] });
  // centre drum with mirrored panels and painted frames
  p.list.push(paintFaces(new THREE.CylinderGeometry(2.1, 2.1, 4.4, 24, 1), (c) => (Math.floor((Math.atan2(c.z, c.x) / TAU + 1) * 12) % 2 ? 0xcfe6ff : 0xffe2ec), { rough: 0.08, metal: 0.85, at: [0, 3.0, 0] }));
  for (let i = 0; i < 12; i++) {
    const a = (i / 12) * TAU;
    p.push(new THREE.CylinderGeometry(0.09, 0.09, 4.4, 8), GOLD, { metal: 0.8, rough: 0.25, at: [Math.cos(a) * 2.13, 3.0, Math.sin(a) * 2.13] });
  }
  // the canopy: red and cream gores, a scalloped valance, rounding boards and lamps
  const roof = new THREE.LatheGeometry([[9.9, 4.85], [9.2, 5.2], [6.4, 5.9], [3.2, 6.9], [1.1, 8.0], [0.12, 8.9]].map(([r, y]) => new THREE.Vector2(r, y)), 96);
  p.list.push(paintFaces(roof, (c) => (Math.floor((Math.atan2(c.z, c.x) / TAU + 1) * 24) % 2 ? RED : 0xfff0cf), { rough: 0.55 }));
  p.list.push(paintFaces(new THREE.CylinderGeometry(9.9, 9.9, 0.55, 96, 1, true), (c) => (Math.floor((Math.atan2(c.z, c.x) / TAU + 1) * 32) % 2 ? 0x1f7ae0 : GOLD), { rough: 0.45, at: [0, 4.58, 0] }));
  for (let i = 0; i < 48; i++) {
    const a = (i / 48) * TAU;
    p.push(new THREE.CircleGeometry(0.63, 12, PI, PI), i % 2 ? RED : 0xfff0cf, { rough: 0.6, rotate: [0, PI / 2 - a], at: [Math.cos(a) * 9.9, 4.31, Math.sin(a) * 9.9] });
  }
  for (let i = 0; i < 96; i++) {
    const a = (i / 96) * TAU;
    p.push(new THREE.SphereGeometry(0.11, 8, 6), 0xfff3b8, { glow: -2, rough: 0.2, at: [Math.cos(a) * 10.0, 4.58, Math.sin(a) * 10.0] });
  }
  p.push(new THREE.CircleGeometry(9.8, 64), 0xffe9bd, { rough: 0.7, rotate: [PI / 2], at: [0, 4.9, 0], glow: 0.08 });
  p.push(new THREE.SphereGeometry(0.42, 16, 12), GOLD, { metal: 0.9, rough: 0.2, at: [0, 9.2, 0] });
  p.push(new THREE.CylinderGeometry(0.05, 0.05, 1.4, 6), GOLD, { metal: 0.9, rough: 0.2, at: [0, 10.0, 0] });
  p.push(new THREE.PlaneGeometry(1.3, 0.6), RED, { rough: 0.7, at: [0.66, 10.35, 0] });
  turn.add(p.mesh({ double: true, name: 'carousel' }));

  // horses on brass poles, two rings
  const body = horseGeometry();
  const coats = [[0xfdfaf2, 0xd92b30, GOLD], [0x2c2b30, 0x1f7ae0, 0xfdfaf2], [0xb0703c, 0x2bb673, 0xf4e2b0], [0xf2cf7a, 0x7a4fd8, 0xfdfaf2], [0xdedad2, 0xff5fa2, 0x6a4326]];
  const kinds = coats.map(([coat, saddle, mane]) => {
    const colourAt = (v) => {
      if (v.y > 0.18 && v.z > -0.12 && v.z < 0.24 && v.y < 0.4) return saddle;
      if (v.y > -0.12 && v.y < 0.2 && v.z > -0.08 && v.z < 0.2) return saddle;
      if ((v.z > 0.58) || (v.y > 0.3 && v.z > -0.58 && v.z < -0.3 && Math.abs(v.x) < 0.07)) return mane;
      if (v.y < -0.58) return 0x3a2a1c;
      return coat;
    };
    const parts = new Parts();
    parts.push(body, colourAt, { rough: 0.35 });
    parts.push(new THREE.SphereGeometry(0.022, 8, 6), 0x15100c, { at: [-0.085, 0.52, -0.7] });
    parts.push(new THREE.SphereGeometry(0.022, 8, 6), 0x15100c, { at: [0.085, 0.52, -0.7] });
    parts.push(new THREE.TorusGeometry(0.1, 0.014, 6, 20), GOLD, { metal: 0.8, rough: 0.3, rotate: [-0.9], at: [0, 0.46, -0.74] });
    return parts.geometry();
  });
  const horses = [];
  const poles = new Parts();
  const ring = (count, radius, offset) => {
    for (let i = 0; i < count; i++) {
      const a = (i / count) * TAU + offset;
      horses.push({ a, radius, phase: i * 1.7 + offset * 3, kind: (i + (radius < 6 ? 2 : 0)) % kinds.length, ride: rng.chance(0.55) });
      poles.push(new THREE.CylinderGeometry(0.045, 0.045, 4.2, 8), GOLD, { metal: 0.9, rough: 0.22, at: [Math.cos(a) * radius, 2.9, Math.sin(a) * radius] });
    }
  };
  ring(14, 7.4, 0);
  ring(10, 5.0, 0.3);
  turn.add(poles.mesh({ name: 'poles' }));
  const meshes = kinds.map((geo, k) => {
    const list = horses.filter((h) => h.kind === k);
    const mesh = new THREE.InstancedMesh(geo, kitMaterial(), list.length);
    mesh.castShadow = true;
    mesh.frustumCulled = false;
    turn.add(mesh);
    list.forEach((h, i) => { h.mesh = mesh; h.i = i; });
    return mesh;
  });
  // riders move with their horses
  const rider = new Parts();
  sitter(rider, 0, 0, 0, PI, rng);
  const riderGeo = rider.geometry();
  const riding = horses.filter((h) => h.ride);
  const riderMesh = new THREE.InstancedMesh(riderGeo, kitMaterial(), riding.length);
  riderMesh.frustumCulled = false;
  riderMesh.castShadow = true;
  turn.add(riderMesh);

  const dummy = new THREE.Object3D();
  updates.push((dt, time) => {
    turn.rotation.y = -time * 0.34;
    for (const h of horses) {
      const y = 2.05 + Math.sin(time * 2.2 + h.phase) * 0.22;
      dummy.position.set(Math.cos(h.a) * h.radius, y, Math.sin(h.a) * h.radius);
      dummy.rotation.set(Math.cos(time * 2.2 + h.phase) * 0.08, -h.a + PI, 0, 'YXZ');
      dummy.updateMatrix();
      h.mesh.setMatrixAt(h.i, dummy.matrix);
    }
    riding.forEach((h, i) => {
      const y = 2.05 + Math.sin(time * 2.2 + h.phase) * 0.22;
      dummy.position.set(Math.cos(h.a) * h.radius, y + 0.2, Math.sin(h.a) * h.radius);
      dummy.rotation.set(0, -h.a + PI, 0, 'YXZ');
      dummy.updateMatrix();
      riderMesh.setMatrixAt(i, dummy.matrix);
    });
    for (const m of meshes) m.instanceMatrix.needsUpdate = true;
    riderMesh.instanceMatrix.needsUpdate = true;
  });
}

// ---------------------------------------------------------------- chair swings
function swings(ctx) {
  const { scene, updates } = ctx;
  const { x, z } = RIDES.swings;
  const rng = new Rng(63);
  const fixed = new Parts();
  fixed.push(new THREE.CylinderGeometry(3.2, 3.5, 1.2, 24), 0x1f7ae0, { rough: 0.5, at: [x, 0.6, z] });
  fixed.push(new THREE.CylinderGeometry(0.75, 1.05, 11, 16), WHITE, { rough: 0.35, at: [x, 6.4, z] });
  for (let i = 0; i < 5; i++) fixed.push(new THREE.TorusGeometry(0.98 - i * 0.045, 0.1, 8, 24), i % 2 ? RED : GOLD, { rough: 0.4, rotate: [PI / 2], at: [x, 2.4 + i * 1.9, z] });
  scene.add(fixed.mesh());

  const turn = new THREE.Group();
  turn.position.set(x, 12, z);
  scene.add(turn);
  const top = new Parts();
  const crown = new THREE.LatheGeometry([[6.4, 0], [5.6, 0.5], [3.4, 1.2], [1.2, 2.4], [0.1, 3.0]].map(([r, y]) => new THREE.Vector2(r, y)), 64);
  top.list.push(paintFaces(crown, (c) => BRIGHT[[0, 2, 1, 3][Math.floor((Math.atan2(c.z, c.x) / TAU + 1) * 16) % 4]], { rough: 0.45 }));
  top.push(new THREE.CylinderGeometry(6.4, 6.4, 0.5, 64, 1, true), WHITE, { rough: 0.4, at: [0, -0.25, 0] });
  for (let i = 0; i < 48; i++) top.push(new THREE.SphereGeometry(0.1, 6, 4), 0xfff3b8, { glow: -2, at: [Math.cos((i / 48) * TAU) * 6.46, -0.25, Math.sin((i / 48) * TAU) * 6.46] });
  top.push(new THREE.SphereGeometry(0.35, 12, 8), GOLD, { metal: 0.9, rough: 0.2, at: [0, 3.2, 0] });
  const N = 16, flare = 0.78, drop = 5.4;
  for (let i = 0; i < N; i++) {
    const a = (i / N) * TAU;
    const hang = 5.7, sx = Math.cos(a), sz = Math.sin(a);
    const r1 = hang + Math.sin(flare) * drop, y1 = -0.4 - Math.cos(flare) * drop;
    for (const off of [-0.025, 0.025]) {
      top.push(strut([Math.cos(a + off) * hang, -0.4, Math.sin(a + off) * hang], [Math.cos(a + off * 0.8) * r1, y1 + 0.5, Math.sin(a + off * 0.8) * r1], 0.018, 4), 0x9aa2ad, { metal: 0.8, rough: 0.35 });
    }
    const c = BRIGHT[i % 6];
    top.push(new THREE.BoxGeometry(0.55, 0.08, 0.5), c, { rotate: [0, -a], at: [sx * r1, y1, sz * r1] });
    top.push(new THREE.BoxGeometry(0.08, 0.6, 0.5), c, { rotate: [0, -a], at: [sx * (r1 - 0.24), y1 + 0.3, sz * (r1 - 0.24)] });
    if (rng.chance(0.75)) sitter(top, sx * r1, y1 + 0.02, sz * r1, PI / 2 - a + PI / 2, rng);
  }
  turn.add(top.mesh({ double: true, name: 'swings' }));
  updates.push((dt, time) => {
    turn.rotation.y = -time * 0.55;
    turn.rotation.z = Math.sin(time * 0.55) * 0.04;
    turn.rotation.x = Math.cos(time * 0.55) * 0.04;
  });
}

// ---------------------------------------------------------------- drop tower
function dropTower(ctx) {
  const { scene, updates } = ctx;
  const { x, z } = RIDES.tower;
  const rng = new Rng(64);
  const H = 38;
  const mast = new Parts();
  const legs = [[-1.1, -1.1], [1.1, -1.1], [1.1, 1.1], [-1.1, 1.1]];
  for (const [lx, lz] of legs) mast.push(strut([x + lx, 0, z + lz], [x + lx, H, z + lz], 0.16), 0xffc400, { rough: 0.4 });
  for (let y = 0; y < H - 1; y += 2.4) {
    for (let k = 0; k < 4; k++) {
      const [ax, az] = legs[k], [bx, bz] = legs[(k + 1) % 4];
      mast.push(strut([x + ax, y, z + az], [x + bx, y + 2.4, z + bz], 0.055, 5), 0xffc400, { rough: 0.4 });
      mast.push(strut([x + ax, y + 2.4, z + az], [x + bx, y + 2.4, z + bz], 0.055, 5), WHITE, { rough: 0.4 });
    }
  }
  mast.push(new THREE.CylinderGeometry(2.4, 1.9, 1.4, 24), RED, { rough: 0.35, at: [x, H + 0.7, z] });
  mast.push(new THREE.ConeGeometry(2.4, 2.2, 24), 0x1f7ae0, { rough: 0.35, at: [x, H + 2.5, z] });
  mast.push(new THREE.CylinderGeometry(4, 4.3, 0.5, 32), 0xbfb8ab, { rough: 0.9, at: [x, 0.25, z] });
  scene.add(mast.mesh());

  const car = new Parts();
  car.push(new THREE.TorusGeometry(2.2, 0.28, 10, 40), 0x1f7ae0, { rough: 0.35, rotate: [PI / 2] });
  for (let i = 0; i < 12; i++) {
    const a = (i / 12) * TAU;
    car.push(new THREE.BoxGeometry(0.6, 1.1, 0.14), RED, { rotate: [0, PI / 2 - a], at: [Math.cos(a) * 2.3, 0.4, Math.sin(a) * 2.3] });
    sitter(car, Math.cos(a) * 2.62, -0.1, Math.sin(a) * 2.62, PI / 2 - a, rng);
  }
  const gondola = car.mesh({ name: 'drop' });
  gondola.position.set(x, 3, z);
  scene.add(gondola);
  updates.push((dt, time) => {
    const t = (time + 3) % 17;
    let y;
    if (t < 3) y = 2.4;
    else if (t < 11) y = 2.4 + (H - 5) * ((t - 3) / 8);
    else if (t < 12.6) y = H - 2.6;
    else if (t < 14.4) y = H - 2.6 - 0.5 * 20 * (t - 12.6) ** 2;
    else y = Math.max(2.4, 4 + Math.sin((t - 14.4) * 5) * 1.6 * Math.exp(-(t - 14.4) * 2));
    gondola.position.y = Math.max(2.4, y);
    gondola.rotation.y = time * 0.12;
  });
}

// ---------------------------------------------------------------- circus tent
function tent(ctx) {
  const { scene } = ctx;
  const { x, z } = RIDES.tent;
  const p = new Parts();
  const stripe = (c) => (Math.floor((Math.atan2(c.z, c.x) / TAU + 1) * 28) % 2 ? RED : 0xfff4dc);
  p.list.push(paintFaces(new THREE.CylinderGeometry(12, 12.2, 4.2, 84, 1, true), stripe, { rough: 0.75, at: [x, 2.1, z] }));
  const roof = new THREE.LatheGeometry([[12.6, 4.1], [10.2, 5.2], [7, 7], [3.8, 9.6], [1.4, 12.2], [0.2, 13.6]].map(([r, y]) => new THREE.Vector2(r, y)), 84);
  p.list.push(paintFaces(roof, (c) => (Math.floor((Math.atan2(c.z, c.x) / TAU + 1) * 28) % 2 ? 0xfff4dc : RED), { rough: 0.7, at: [x, 0, z] }));
  for (let i = 0; i < 56; i++) {
    const a = (i / 56) * TAU;
    p.push(new THREE.CircleGeometry(0.7, 10, PI, PI), i % 2 ? 0x1f7ae0 : GOLD, { rough: 0.6, rotate: [0, PI / 2 - a], at: [x + Math.cos(a) * 12.62, 4.12, z + Math.sin(a) * 12.62] });
  }
  // the way in faces the walk to the east
  p.push(new THREE.BoxGeometry(0.4, 3.4, 4.2), 0x58202a, { rough: 0.9, at: [x + 12.1, 1.7, z] });
  for (const dz of [-2.3, 2.3]) {
    p.push(new THREE.CylinderGeometry(0.2, 0.2, 4.6, 12), GOLD, { metal: 0.7, rough: 0.3, at: [x + 12.5, 2.3, z + dz] });
    p.push(new THREE.SphereGeometry(0.34, 12, 8), RED, { at: [x + 12.5, 4.8, z + dz] });
  }
  p.push(new THREE.CylinderGeometry(0.08, 0.08, 2.6, 8), GOLD, { metal: 0.8, at: [x, 14.6, z] });
  p.push(new THREE.ConeGeometry(0.55, 1.8, 3), 0x1f7ae0, { rotate: [0, 0, -PI / 2], scale: [1, 1, 0.06], at: [x + 0.9, 15.4, z] });
  scene.add(p.mesh({ double: true, name: 'tent' }));
}

// ---------------------------------------------------------------- teacups
function teacups(ctx) {
  const { scene, updates } = ctx;
  const { x, z } = RIDES.teacups;
  const rng = new Rng(65);
  const base = new Parts();
  base.list.push(paintFaces(new THREE.CylinderGeometry(8.4, 8.6, 0.5, 48), (c) => (Math.floor((Math.atan2(c.z, c.x) / TAU + 1) * 24) % 2 ? 0xff9ec4 : 0xfff4dc), { rough: 0.6, at: [x, 0.3, z] }));
  base.push(new THREE.CylinderGeometry(1.0, 1.4, 1.8, 20), 0x7a4fd8, { rough: 0.4, at: [x, 1.4, z] });
  base.push(new THREE.SphereGeometry(1.3, 24, 16), 0xfff4dc, { rough: 0.35, at: [x, 3.0, z] });
  base.push(new THREE.TorusGeometry(0.7, 0.18, 10, 24), 0x14b8c4, { rotate: [0, 0.4], at: [x + 1.35, 3.0, z] });
  scene.add(base.mesh());
  const profile = [[0.2, 0], [1.0, 0.05], [1.25, 0.45], [1.42, 1.05], [1.46, 1.1], [1.36, 1.1], [1.18, 0.5], [0.95, 0.22], [0.2, 0.2]].map(([r, y]) => new THREE.Vector2(r, y));
  const cups = [];
  for (let i = 0; i < 6; i++) {
    const c = new Parts();
    const colour = BRIGHT[i];
    c.list.push(paintFaces(new THREE.LatheGeometry(profile, 40), (f) => (f.y > 0.55 && f.y < 0.85 && Math.hypot(f.x, f.z) > 1.2 ? WHITE : colour), { rough: 0.3 }));
    c.push(new THREE.TorusGeometry(0.34, 0.09, 8, 20), colour, { rough: 0.3, at: [1.55, 0.7, 0] });
    c.push(new THREE.CylinderGeometry(1.75, 1.75, 0.09, 32), WHITE, { rough: 0.3, at: [0, -0.04, 0] });
    for (let k = 0; k < 3; k++) {
      if (rng.chance(0.3)) continue;
      const a = (k / 3) * TAU;
      sitter(c, Math.cos(a) * 0.7, 0.4, Math.sin(a) * 0.7, -a - PI / 2, rng);
    }
    const mesh = c.mesh({ double: true, name: 'cup' });
    scene.add(mesh);
    cups.push(mesh);
  }
  updates.push((dt, time) => {
    cups.forEach((cup, i) => {
      const a = (i / 6) * TAU + time * 0.4;
      cup.position.set(x + Math.cos(a) * 5.4, 0.66, z + Math.sin(a) * 5.4);
      cup.rotation.y = time * (0.9 + (i % 3) * 0.35) * (i % 2 ? 1 : -1);
    });
  });
}

export function createRides(ctx) {
  ferrisWheel(ctx);
  carousel(ctx);
  swings(ctx);
  dropTower(ctx);
  tent(ctx);
  teacups(ctx);
}
