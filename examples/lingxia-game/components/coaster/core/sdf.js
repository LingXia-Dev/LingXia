// Signed distance shapes and a surface-nets mesher, for the organic things: hands, carousel horses, swans.
import * as THREE from 'three/webgpu';

/** Round cone from a (radius ra) to b (radius rb). */
export function limb(ax, ay, az, bx, by, bz, ra, rb = ra) {
  const dx = bx - ax, dy = by - ay, dz = bz - az;
  const l2 = dx * dx + dy * dy + dz * dz || 1e-9;
  const R = Math.max(ra, rb);
  const f = (x, y, z) => {
    let t = ((x - ax) * dx + (y - ay) * dy + (z - az) * dz) / l2;
    t = t < 0 ? 0 : t > 1 ? 1 : t;
    const px = x - ax - dx * t, py = y - ay - dy * t, pz = z - az - dz * t;
    return Math.sqrt(px * px + py * py + pz * pz) - (ra + (rb - ra) * t);
  };
  f.box = [Math.min(ax, bx) - R, Math.min(ay, by) - R, Math.min(az, bz) - R, Math.max(ax, bx) + R, Math.max(ay, by) + R, Math.max(az, bz) + R];
  return f;
}

export function ellipsoid(cx, cy, cz, rx, ry, rz) {
  const f = (x, y, z) => {
    const px = (x - cx) / rx, py = (y - cy) / ry, pz = (z - cz) / rz;
    const k0 = Math.sqrt(px * px + py * py + pz * pz);
    const qx = px / rx, qy = py / ry, qz = pz / rz;
    const k1 = Math.sqrt(qx * qx + qy * qy + qz * qz);
    return k1 ? (k0 * (k0 - 1)) / k1 : -Math.min(rx, ry, rz);
  };
  f.box = [cx - rx, cy - ry, cz - rz, cx + rx, cy + ry, cz + rz];
  return f;
}

/** Union of shapes with smooth blends. Items: [shape, blendRadius]. */
export function blend(items) {
  return (x, y, z) => {
    let d = 1e9;
    for (let i = 0; i < items.length; i++) {
      const [shape, k] = items[i];
      const b = shape.box;
      // skip shapes that cannot matter here
      const ex = Math.max(b[0] - x, x - b[3], 0), ey = Math.max(b[1] - y, y - b[4], 0), ez = Math.max(b[2] - z, z - b[5], 0);
      if (ex * ex + ey * ey + ez * ez > (Math.max(d, 0) + k) ** 2) continue;
      const e = shape(x, y, z);
      if (k <= 0) d = Math.min(d, e);
      else {
        const h = Math.max(k - Math.abs(d - e), 0) / k;
        d = Math.min(d, e) - h * h * k * 0.25;
      }
    }
    return d;
  };
}

/** Meshes the zero surface of `field` inside [min, max] with cubic cells of `voxel` metres. */
export function surfaceNets(field, min, max, voxel, { smooth = 1 } = {}) {
  const nx = Math.ceil((max[0] - min[0]) / voxel) + 1;
  const ny = Math.ceil((max[1] - min[1]) / voxel) + 1;
  const nz = Math.ceil((max[2] - min[2]) / voxel) + 1;
  const v = new Float32Array(nx * ny * nz);
  for (let k = 0; k < nz; k++) {
    for (let j = 0; j < ny; j++) {
      for (let i = 0; i < nx; i++) v[(k * ny + j) * nx + i] = field(min[0] + i * voxel, min[1] + j * voxel, min[2] + k * voxel);
    }
  }
  const at = (i, j, k) => v[(k * ny + j) * nx + i];
  const cell = new Int32Array((nx - 1) * (ny - 1) * (nz - 1)).fill(-1);
  const ci = (i, j, k) => (k * (ny - 1) + j) * (nx - 1) + i;
  const verts = [];
  const corners = [[0, 0, 0], [1, 0, 0], [0, 1, 0], [1, 1, 0], [0, 0, 1], [1, 0, 1], [0, 1, 1], [1, 1, 1]];
  const edges = [[0, 1], [2, 3], [4, 5], [6, 7], [0, 2], [1, 3], [4, 6], [5, 7], [0, 4], [1, 5], [2, 6], [3, 7]];
  const val = new Float32Array(8);
  for (let k = 0; k < nz - 1; k++) {
    for (let j = 0; j < ny - 1; j++) {
      for (let i = 0; i < nx - 1; i++) {
        let mask = 0;
        for (let c = 0; c < 8; c++) {
          val[c] = at(i + corners[c][0], j + corners[c][1], k + corners[c][2]);
          if (val[c] < 0) mask |= 1 << c;
        }
        if (mask === 0 || mask === 255) continue;
        let x = 0, y = 0, z = 0, n = 0;
        for (const [a, b] of edges) {
          if ((val[a] < 0) === (val[b] < 0)) continue;
          const t = val[a] / (val[a] - val[b]);
          x += corners[a][0] + (corners[b][0] - corners[a][0]) * t;
          y += corners[a][1] + (corners[b][1] - corners[a][1]) * t;
          z += corners[a][2] + (corners[b][2] - corners[a][2]) * t;
          n++;
        }
        cell[ci(i, j, k)] = verts.length / 3;
        verts.push(min[0] + (i + x / n) * voxel, min[1] + (j + y / n) * voxel, min[2] + (k + z / n) * voxel);
      }
    }
  }
  const index = [];
  const quad = (a, b, c, d, flip) => {
    if (a < 0 || b < 0 || c < 0 || d < 0) return;
    if (flip) index.push(a, c, b, b, c, d);
    else index.push(a, b, c, b, d, c);
  };
  for (let k = 0; k < nz - 1; k++) {
    for (let j = 0; j < ny - 1; j++) {
      for (let i = 0; i < nx - 1; i++) {
        const inside = at(i, j, k) < 0;
        // x edge
        if (j > 0 && k > 0 && inside !== (at(i + 1, j, k) < 0)) {
          quad(cell[ci(i, j - 1, k - 1)], cell[ci(i, j, k - 1)], cell[ci(i, j - 1, k)], cell[ci(i, j, k)], !inside);
        }
        // y edge
        if (i > 0 && k > 0 && inside !== (at(i, j + 1, k) < 0)) {
          quad(cell[ci(i - 1, j, k - 1)], cell[ci(i - 1, j, k)], cell[ci(i, j, k - 1)], cell[ci(i, j, k)], !inside);
        }
        // z edge
        if (i > 0 && j > 0 && inside !== (at(i, j, k + 1) < 0)) {
          quad(cell[ci(i - 1, j - 1, k)], cell[ci(i, j - 1, k)], cell[ci(i - 1, j, k)], cell[ci(i, j, k)], !inside);
        }
      }
    }
  }
  const pos = new Float32Array(verts);
  const normal = new Float32Array(pos.length);
  const e = voxel * 0.6 * smooth;
  for (let i = 0; i < pos.length; i += 3) {
    const x = pos[i], y = pos[i + 1], z = pos[i + 2];
    let gx = field(x + e, y, z) - field(x - e, y, z);
    let gy = field(x, y + e, z) - field(x, y - e, z);
    let gz = field(x, y, z + e) - field(x, y, z - e);
    const l = Math.hypot(gx, gy, gz) || 1;
    normal[i] = gx / l;
    normal[i + 1] = gy / l;
    normal[i + 2] = gz / l;
  }
  const g = new THREE.BufferGeometry();
  g.setAttribute('position', new THREE.BufferAttribute(pos, 3));
  g.setAttribute('normal', new THREE.BufferAttribute(normal, 3));
  g.setIndex(index);
  return g;
}
