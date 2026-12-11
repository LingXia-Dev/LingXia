// The station: two decks either side of the track under a striped gable roof, stairs, queue rails, the
// operator's booth and the ride's name in lights.
import * as THREE from 'three/webgpu';
import { Parts, strut } from '../core/kit.js';
import { canvasTexture } from '../core/textures.js';
import { PI } from '../core/math.js';

const RED = 0xd92b30, WHITE = 0xf6f2ea, GOLD = 0xf2b632, STEEL = 0xb9c0ca, DECK = 0xc8ad86, BLUE = 0x1f5fc4;
const X0 = 8, X1 = 30, Z = 135, TOP = 3.45;

function nameBoard() {
  return canvasTexture(1024, 192, (g) => {
    g.fillStyle = '#c4161c';
    g.fillRect(0, 0, 1024, 192);
    g.strokeStyle = '#ffd76a';
    g.lineWidth = 10;
    g.strokeRect(14, 14, 996, 164);
    g.fillStyle = '#fff1b8';
    for (let x = 44; x < 1000; x += 40) {
      g.beginPath();
      g.arc(x, 31, 6, 0, PI * 2);
      g.arc(x, 161, 6, 0, PI * 2);
      g.fill();
    }
    g.fillStyle = '#fff8e6';
    g.font = 'italic 900 96px "Trebuchet MS", "Segoe UI", sans-serif';
    g.textAlign = 'center';
    g.textBaseline = 'middle';
    g.fillText('CRIMSON COMET', 512, 100, 900);
  });
}

export function createStation({ scene }) {
  const p = new Parts();
  const box = (w, h, d, colour, x, y, z, opts = {}) => p.push(new THREE.BoxGeometry(w, h, d), colour, { rough: 0.7, ...opts, at: [x, y, z] });
  const len = X1 - X0, mid = (X0 + X1) / 2;

  for (const side of [1, -1]) {
    const inner = Z + side * 0.98, outer = Z + side * 5.0, centre = (inner + outer) / 2;
    // deck planks, edge beam, safety line
    for (let x = X0; x < X1 - 0.01; x += 0.5) box(0.47, 0.12, 4.02, x % 1 < 0.1 ? DECK : 0xbfa27a, x + 0.25, TOP - 0.06, centre);
    box(len, 0.34, 0.16, 0x4a4f59, mid, TOP - 0.28, inner + side * 0.08);
    box(len, 0.012, 0.22, 0xffd000, mid, TOP + 0.008, inner + side * 0.24, { rough: 0.5 });
    // posts and the candy-striped skirt
    for (let x = X0 + 0.3; x <= X1; x += 4.3) {
      p.push(new THREE.CylinderGeometry(0.14, 0.14, TOP, 10), WHITE, { rough: 0.4, at: [x, TOP / 2, inner + side * 0.4] });
      p.push(new THREE.CylinderGeometry(0.14, 0.14, TOP, 10), WHITE, { rough: 0.4, at: [x, TOP / 2, outer - side * 0.2] });
    }
    for (let i = 0; i < Math.round(len / 0.9); i++) box(len / Math.round(len / 0.9), 2.0, 0.08, i % 2 ? WHITE : RED, X0 + (i + 0.5) * (len / Math.round(len / 0.9)), 2.2, outer);
    // outer railing, broken where the stairs arrive
    const gap = side > 0 ? [26.8, 29.8] : [8.2, 11.2];
    for (let x = X0; x <= X1; x += 0.55) {
      if (x > gap[0] && x < gap[1]) continue;
      box(0.05, 1.0, 0.05, STEEL, x, TOP + 0.5, outer - side * 0.08, { metal: 0.7, rough: 0.35 });
    }
    for (const [a, b] of [[X0, gap[0]], [gap[1], X1]]) {
      if (b - a > 0.3) box(b - a, 0.08, 0.1, RED, (a + b) / 2, TOP + 1.04, outer - side * 0.08, { rough: 0.35 });
    }
    // loading gates along the platform edge
    for (let i = 0; i < 9; i++) {
      const x = 12.4 + i * 1.375;
      box(0.07, 0.9, 0.07, STEEL, x, TOP + 0.45, inner + side * 0.62, { metal: 0.7, rough: 0.35 });
      if (i % 2 === 0) {
        box(1.0, 0.06, 0.05, BLUE, x + 0.6, TOP + 0.84, inner + side * 0.62, { rough: 0.35 });
        box(1.0, 0.06, 0.05, BLUE, x + 0.6, TOP + 0.5, inner + side * 0.62, { rough: 0.35 });
      }
    }
    // roof columns
    for (let x = X0 + 0.2; x <= X1; x += 5.4) {
      p.push(new THREE.CylinderGeometry(0.11, 0.13, 4.25, 12), WHITE, { rough: 0.35, at: [x, TOP + 2.12, outer - side * 0.25] });
      p.push(new THREE.SphereGeometry(0.17, 10, 8), GOLD, { metal: 0.7, rough: 0.3, at: [x, TOP + 4.2, outer - side * 0.25] });
      p.push(strut([x, TOP + 3.4, outer - side * 0.25], [x + 0.9, TOP + 4.2, outer - side * 0.25], 0.04, 6), WHITE);
    }
    // stairs down to the ground
    const sx = side > 0 ? 28.3 : 9.7;
    const steps = 17;
    for (let i = 0; i < steps; i++) {
      const y = TOP - (i + 1) * (TOP / steps);
      box(2.6, 0.12, 0.38, 0xa98c66, sx, y + 0.06, outer + side * (i + 0.5) * 0.36);
    }
    for (const dx of [-1.38, 1.38]) {
      p.push(strut([sx + dx, TOP + 0.95, outer], [sx + dx, 1.0, outer + side * steps * 0.36], 0.05, 8), RED, { rough: 0.35 });
      p.push(strut([sx + dx, TOP - 0.1, outer], [sx + dx, 0, outer + side * steps * 0.36], 0.09, 6), WHITE);
      for (let i = 0; i <= steps; i += 3) {
        const y = TOP - i * (TOP / steps);
        box(0.05, 0.95, 0.05, STEEL, sx + dx, y + 0.47, outer + side * i * 0.36, { metal: 0.7, rough: 0.35 });
      }
    }
  }

  // roof: red and cream bays, scalloped hem, ridge flags
  const eave = TOP + 4.3, ridge = TOP + 6.1, half = 5.7;
  const slope = Math.atan2(ridge - eave, half), run = Math.hypot(half, ridge - eave);
  const bays = 16, bw = (len + 1) / bays;
  for (let i = 0; i < bays; i++) {
    const x = X0 - 0.5 + (i + 0.5) * bw;
    const colour = i % 2 ? 0xfff1d4 : RED;
    for (const side of [1, -1]) {
      p.push(new THREE.BoxGeometry(bw, 0.09, run), colour, { rough: 0.65, rotate: [side * slope], at: [x, (eave + ridge) / 2, Z + side * half / 2] });
      p.push(new THREE.CircleGeometry(bw / 2, 12, PI, PI), colour, { rough: 0.65, at: [x, eave - 0.22, Z + side * (half + 0.01)] });
      p.push(new THREE.PlaneGeometry(bw, 0.24), colour, { rough: 0.65, at: [x, eave - 0.11, Z + side * (half + 0.012)] });
    }
  }
  box(len + 1.2, 0.18, 0.18, GOLD, mid, ridge + 0.05, Z, { metal: 0.6, rough: 0.3 });
  for (const x of [X0 - 0.5, mid, X1 + 0.5]) {
    p.push(new THREE.CylinderGeometry(0.05, 0.05, 2.2, 6), STEEL, { metal: 0.8, at: [x, ridge + 1.1, Z] });
    p.push(new THREE.ConeGeometry(0.45, 1.5, 3), x === mid ? 0xffd000 : BLUE, { rotate: [0, 0, -PI / 2], scale: [1, 1, 0.05], at: [x + 0.76, ridge + 1.85, Z] });
  }
  // lamps strung under the eaves
  for (let x = X0; x <= X1; x += 0.7) {
    for (const side of [1, -1]) p.push(new THREE.SphereGeometry(0.075, 8, 6), 0xfff0b0, { glow: -1.8, at: [x, eave - 0.34, Z + side * (half - 0.12)] });
  }

  // operator booth at the front of the loading deck
  box(2.0, 1.1, 1.6, BLUE, 9.4, TOP + 0.55, Z + 3.9);
  box(2.0, 0.06, 1.6, 0x9fd0ff, 9.4, TOP + 1.13, Z + 3.9, { rough: 0.1, metal: 0.4 });
  for (const [dx, dz] of [[-0.96, -0.76], [0.96, -0.76], [-0.96, 0.76], [0.96, 0.76]]) box(0.08, 1.2, 0.08, WHITE, 9.4 + dx, TOP + 1.7, Z + 3.9 + dz);
  box(2.2, 0.14, 1.8, RED, 9.4, TOP + 2.36, Z + 3.9);
  box(0.9, 0.1, 0.4, 0x2a2f38, 9.4, TOP + 1.2, Z + 3.4);
  for (const [dx, c] of [[-0.25, 0xff2b2b], [0, 0x2bff6a], [0.25, 0xffd000]]) p.push(new THREE.SphereGeometry(0.07, 8, 6), c, { glow: 0.7, at: [9.4 + dx, TOP + 1.27, Z + 3.4] });

  // queue switchback
  for (let row = 0; row < 4; row++) {
    const z = 146.4 + row * 2.1;
    const from = row % 2 ? 11 : 9, to = row % 2 ? 29.4 : 27.4;
    for (let x = from; x <= to + 0.01; x += 2.3) p.push(new THREE.CylinderGeometry(0.045, 0.045, 1.05, 8), STEEL, { metal: 0.8, rough: 0.3, at: [x, 0.52, z] });
    for (const y of [0.62, 1.02]) box(to - from, 0.05, 0.05, y > 1 ? RED : STEEL, (from + to) / 2, y, z, { rough: 0.35 });
  }
  box(23, 0.05, 8.4, 0xcbb894, 19.2, 0.03, 149.4, { rough: 0.95 });

  scene.add(p.mesh({ double: true, name: 'station' }));

  // the name, both long sides, standing on the eaves
  const board = new THREE.MeshStandardNodeMaterial({ map: nameBoard(), roughness: 0.45 });
  for (const side of [1, -1]) {
    const sign = new THREE.Mesh(new THREE.PlaneGeometry(10.6, 2.0), board);
    sign.position.set(mid, eave + 1.0, Z + side * (half + 0.16));
    sign.rotation.y = side > 0 ? 0 : PI;
    sign.castShadow = true;
    scene.add(sign);
  }
}
