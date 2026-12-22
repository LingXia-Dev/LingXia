// Lofted and rounded building blocks for the cars.
import * as THREE from 'three/webgpu';
import { RoundedBoxGeometry } from 'three/addons/geometries/RoundedBoxGeometry.js';
import { mergeGeometries } from 'three/addons/utils/BufferGeometryUtils.js';

/** Skins closed 2D profiles placed along z. sections: [{ z, points: [[x,y],...] }], all with equal counts. */
export function loft(sections, { capStart = true, capEnd = true } = {}) {
  const K = sections[0].points.length;
  const pos = [];
  const idx = [];
  for (const { z, points } of sections) for (const [x, y] of points) pos.push(x, y, z);
  for (let s = 0; s < sections.length - 1; s++) {
    for (let k = 0; k < K; k++) {
      const a = s * K + k, b = s * K + ((k + 1) % K), c = a + K, d = b + K;
      idx.push(a, c, b, b, c, d);
    }
  }
  const cap = (s, flip) => {
    const base = pos.length / 3;
    const { z, points } = sections[s];
    let cx = 0, cy = 0;
    for (const [x, y] of points) { cx += x / K; cy += y / K; }
    pos.push(cx, cy, z);
    for (const [x, y] of points) pos.push(x, y, z);
    for (let k = 0; k < K; k++) {
      const a = base + 1 + k, b = base + 1 + ((k + 1) % K);
      if (flip) idx.push(base, a, b);
      else idx.push(base, b, a);
    }
  };
  if (capStart) cap(0, false);
  if (capEnd) cap(sections.length - 1, true);
  const g = new THREE.BufferGeometry();
  g.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3));
  g.setIndex(idx);
  g.computeVertexNormals();
  // make sure the surface faces outwards
  const p = g.attributes.position;
  let volume = 0;
  const A = new THREE.Vector3(), B = new THREE.Vector3(), C = new THREE.Vector3();
  for (let i = 0; i < idx.length; i += 3) {
    A.fromBufferAttribute(p, idx[i]);
    B.fromBufferAttribute(p, idx[i + 1]);
    C.fromBufferAttribute(p, idx[i + 2]);
    volume += A.dot(B.cross(C));
  }
  if (volume < 0) {
    for (let i = 0; i < idx.length; i += 3) { const t = idx[i + 1]; idx[i + 1] = idx[i + 2]; idx[i + 2] = t; }
    g.setIndex(idx);
    g.computeVertexNormals();
  }
  return g;
}

export function superellipse(cx, cy, rx, ry, n = 3, count = 32) {
  const out = [];
  for (let i = 0; i < count; i++) {
    const a = (i / count) * Math.PI * 2;
    const c = Math.cos(a), s = Math.sin(a);
    out.push([cx + rx * Math.sign(c) * Math.abs(c) ** (2 / n), cy + ry * Math.sign(s) * Math.abs(s) ** (2 / n)]);
  }
  return out;
}

export function rounded(w, h, d, r, x = 0, y = 0, z = 0, rx = 0) {
  const g = new RoundedBoxGeometry(w, h, d, 3, Math.min(r, w / 2.1, h / 2.1, d / 2.1));
  if (rx) g.rotateX(rx);
  g.translate(x, y, z);
  return g;
}

/** A tube from a to b with rounded ends. */
export function rod(a, b, radius, sides = 10) {
  const from = new THREE.Vector3(...a), to = new THREE.Vector3(...b);
  const d = to.clone().sub(from);
  const len = d.length();
  const g = new THREE.CylinderGeometry(radius, radius, len, sides, 1, true);
  const q = new THREE.Quaternion().setFromUnitVectors(new THREE.Vector3(0, 1, 0), d.normalize());
  g.applyQuaternion(q);
  g.translate((from.x + to.x) / 2, (from.y + to.y) / 2, (from.z + to.z) / 2);
  const caps = [from, to].map((p) => new THREE.SphereGeometry(radius, sides, 6).translate(p.x, p.y, p.z));
  return merge([g, ...caps]);
}

/** Merges geometries after reducing them to position + normal (+uv), so any mix works. */
export function merge(list) {
  const clean = list.map((g) => {
    const n = g.index ? g.toNonIndexed() : g.clone();
    for (const name of Object.keys(n.attributes)) if (name !== 'position' && name !== 'normal') n.deleteAttribute(name);
    return n;
  });
  return mergeGeometries(clean);
}
