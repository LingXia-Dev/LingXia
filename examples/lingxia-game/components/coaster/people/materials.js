// Surfaces for the riders: woven cloth with folds, skin with warmth bleeding through, a painted face and stranded
// hair. All are tinted per instance, so these colour nodes are multipliers.
import * as THREE from 'three/webgpu';
import {
  Fn, vec2, vec3, float, positionGeometry, positionView, normalViewGeometry, mx_noise_float, mix, step, abs, length,
  dFdx, dFdy, normalize, cross, dot, sign,
} from 'three/tsl';
import { tunnelAO } from '../core/gpu.js';

/** Tilts the shading normal by the slope of a procedural height field (metres), found from screen derivatives. */
export const bumped = (height) => Fn(() => {
  const dpx = dFdx(positionView), dpy = dFdy(positionView);
  const n = normalViewGeometry;
  const r1 = cross(dpy, n), r2 = cross(n, dpx);
  const det = dot(dpx, r1);
  const slope = sign(det).mul(dFdx(height).mul(r1).add(dFdy(height).mul(r2)));
  return normalize(n.mul(abs(det)).sub(slope));
})();

const standard = (options) => {
  const m = new THREE.MeshStandardNodeMaterial({ color: 0xffffff, ...options });
  m.aoNode = tunnelAO;
  return m;
};

/** `size` turns a unit limb or ball back into metres, so the noise is the same scale on every part. */
export function clothMaterial(size = 1) {
  const m = standard({ roughness: 0.9 });
  const p = positionGeometry.mul(size);
  const folds = mx_noise_float(p.mul(vec3(17, 38, 17)));
  m.colorNode = vec3(float(1).add(folds.mul(0.13)).add(mx_noise_float(p.mul(70)).mul(0.025)));
  // folds only: weave-sized bumps are smaller than a pixel quad and turn into sandpaper
  m.normalNode = bumped(folds.mul(0.0022));
  return m;
}

const fleshTone = (p) => vec3(float(1).add(mx_noise_float(p.mul(42)).mul(0.08)))
  .add(vec3(0.05, -0.01, -0.012).mul(mx_noise_float(p.mul(17))));

export function skinMaterial(size = 1) {
  const m = standard({ roughness: 0.55 });
  m.colorNode = fleshTone(positionGeometry.mul(size));
  m.emissiveNode = vec3(0.012, 0.004, 0.002);
  return m;
}

/** The head: eyes with a little white, brows, lips and a flush on the cheeks, in the head's own coordinates. */
export function faceMaterial() {
  const m = standard({ roughness: 0.52 });
  m.colorNode = Fn(() => {
    const p = positionGeometry;
    const x = p.x, y = p.y, front = step(p.z, -0.055);
    const col = fleshTone(p).toVar();
    const between = (v, a, b) => step(a, v).mul(step(v, b));
    const socket = length(vec2(abs(x).sub(0.03), y.sub(0.002).mul(1.7)));
    col.assign(mix(col, vec3(1.35, 1.45, 1.55), step(socket, 0.0125).mul(front).mul(0.55)));
    col.assign(mix(col, vec3(0.1, 0.08, 0.07), step(length(vec2(abs(x).sub(0.029), y.sub(0.002))), 0.0052).mul(front)));
    col.assign(mix(col, vec3(0.45, 0.36, 0.3), between(y.sub(abs(x).sub(0.03).mul(-0.1)), 0.015, 0.023).mul(between(abs(x), 0.012, 0.05)).mul(front)));
    col.assign(mix(col, vec3(0.9, 0.55, 0.55), between(y, -0.077, -0.061).mul(step(abs(x), 0.023)).mul(front)));
    col.assign(mix(col, col.mul(vec3(1.08, 0.86, 0.86)), step(length(vec2(abs(x).sub(0.045), y.add(0.028))), 0.02).mul(0.5).mul(front)));
    return col;
  })();
  m.emissiveNode = vec3(0.012, 0.004, 0.002);
  return m;
}

export function hairMaterial() {
  const m = standard({ roughness: 0.5 });
  const p = positionGeometry;
  const strands = mx_noise_float(p.mul(vec3(120, 16, 120)));
  m.colorNode = vec3(float(1).add(strands.mul(0.3)).add(mx_noise_float(p.mul(38)).mul(0.2)));
  m.normalNode = bumped(strands.mul(0.0011));
  return m;
}
